//! Complete-image accounting, without a platform or copied CF.

use crate::common;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use ibcmd_cf::payload::{PayloadEncoding, encode_payload};
use ibcmd_core::limits::ResourceLimits;
use ibcmd_rs::metadata_model::{
    DescriptorContext, compile_descriptor,
    index::ConfigIndex,
    root::{ConfigurationFacts, ConfigurationShape, root_row, section_class_ids, version_row},
};
use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
use serde_json::Value;

const CONFIG: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const OPAQUE: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb.0";
const SECOND_OPAQUE: &str = "cccccccc-cccc-4ccc-8ccc-cccccccccccc.0";
const FIRST_VERSION: &str = "11111111-1111-4111-8111-111111111111";
const NEXT_VERSION: &str = "22222222-2222-4222-8222-222222222222";

struct TempDirectory(PathBuf);

impl TempDirectory {
    fn new() -> Self {
        static SEQUENCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "ibcmd-cf-opaque-{}-{nonce}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn packed(name: &str, text: &str) -> Format15Element {
    let payload = encode_payload(
        PayloadEncoding::RawDeflate,
        text.as_bytes(),
        ResourceLimits::default(),
    )
    .unwrap();
    Format15Element::named(name, Some(payload))
}

/// Use the production metadata-model compiler's complete seven-section root, not
/// a permissive fallback header that cannot own a ConfigDumpInfo inventory.
fn canonical_configuration_entries(name: &str) -> Vec<Format15Element> {
    configuration_entries_with(name, std::convert::identity)
}

fn configuration_entries_with(
    name: &str,
    edit: impl FnOnce(Vec<u8>) -> Vec<u8>,
) -> Vec<Format15Element> {
    let mut internal = String::new();
    for (i, class) in section_class_ids().into_iter().enumerate() {
        internal.push_str(&format!(
            "<xr:ContainedObject><xr:ClassId>{class}</xr:ClassId><xr:ObjectId>aaaaaaaa-aaaa-4aaa-8aaa-0000000001{:02x}</xr:ObjectId></xr:ContainedObject>",
            i + 1
        ));
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" version=\"2.20\">\
         <Configuration uuid=\"{CONFIG}\"><InternalInfo>{internal}</InternalInfo><Properties>\
         <Name>{name}</Name><Synonym/><Comment/><NamePrefix/><ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>\
         <DefaultRunMode>ManagedApplication</DefaultRunMode><UsePurposes><v8:Value xsi:type=\"app:ApplicationUsePurpose\">PlatformApplication</v8:Value></UsePurposes>\
         <ScriptVariant>Russian</ScriptVariant><DefaultRoles/><Vendor/><Version/><UpdateCatalogAddress/><IncludeHelpInContents>false</IncludeHelpInContents>\
         <UseManagedFormInOrdinaryApplication>false</UseManagedFormInOrdinaryApplication><UseOrdinaryFormInManagedApplication>false</UseOrdinaryFormInManagedApplication>\
         <AdditionalFullTextSearchDictionaries/><CommonSettingsStorage/><ReportsUserSettingsStorage/><ReportsVariantsStorage/><FormDataSettingsStorage/>\
         <DynamicListsUserSettingsStorage/><URLExternalDataStorage/><Content/><DefaultReportForm/><DefaultReportVariantForm/><DefaultReportSettingsForm/>\
         <DefaultReportAppearanceTemplate/><DefaultDynamicListSettingsForm/><DefaultSearchForm/><DefaultDataHistoryChangeHistoryForm/>\
         <DefaultDataHistoryVersionDataForm/><DefaultDataHistoryVersionDifferencesForm/><DefaultCollaborationSystemUsersChoiceForm/>\
         <RequiredMobileApplicationPermissions/><StandaloneConfigurationRestrictionRoles/><MobileApplicationURLs/>\
         <AllowedIncomingShareRequestTypes/><MainClientApplicationWindowMode>Normal</MainClientApplicationWindowMode><DefaultInterface/><DefaultStyle/>\
         <DefaultLanguage/><BriefInformation/><DetailedInformation/><Copyright/><VendorInformationAddress/><ConfigurationInformationAddress/>\
         <DataLockControlMode>Managed</DataLockControlMode><ObjectAutonumerationMode>NotAutoFree</ObjectAutonumerationMode><ModalityUseMode>DontUse</ModalityUseMode>\
         <SynchronousPlatformExtensionAndAddInCallUseMode>DontUse</SynchronousPlatformExtensionAndAddInCallUseMode><InterfaceCompatibilityMode>Taxi</InterfaceCompatibilityMode>\
         <DatabaseTablespacesUseMode>DontUse</DatabaseTablespacesUseMode><CompatibilityMode>Version8_3_27</CompatibilityMode><DefaultConstantsForm/>\
         </Properties><ChildObjects/></Configuration></MetaDataObject>"
    );
    let context = DescriptorContext {
        root: PathBuf::from("."),
        index: ConfigIndex::default(),
        source: ibcmd_metadata_blob::MetadataSourceContext::new(PathBuf::from(".")),
        version: "2.20".into(),
    };
    let config_plain = compile_descriptor(
        "Configuration",
        Path::new("Configuration.xml"),
        xml.as_bytes(),
        &context,
    )
    .unwrap();
    let facts = ConfigurationFacts {
        uuid: CONFIG.to_owned(),
        compatibility: 80327,
        shape: ConfigurationShape::V68,
        features: Vec::new(),
    };
    [
        ("root", root_row(&facts)),
        ("version", version_row(&facts).unwrap()),
        (CONFIG, edit(config_plain)),
    ]
    .into_iter()
    .map(|(entry_name, plain)| {
        let payload = encode_payload(
            PayloadEncoding::RawDeflate,
            &plain,
            ResourceLimits::default(),
        )
        .unwrap();
        Format15Element::named(entry_name, Some(payload))
    })
    .collect()
}

fn configuration(name: &str) -> Format15Element {
    canonical_configuration_entries(name).pop().unwrap()
}

fn archive(name: &str, opaque: bool) -> Vec<u8> {
    let mut elements = vec![configuration(name)];
    if opaque {
        elements.push(packed(OPAQUE, "unrecognized clean-room body"));
    }
    write_format15_to_vec(&Format15Document::new(7, elements)).unwrap()
}

fn versioned_archive(
    name: &str,
    generation: u32,
    config_version: &str,
    body_version: &str,
) -> Vec<u8> {
    let mut elements = versioned_entries(name, generation, config_version, body_version);
    elements.push(packed(
        SECOND_OPAQUE,
        &format!("unrecognized clean-room body {body_version}"),
    ));
    write_format15_to_vec(&Format15Document::new(7, elements)).unwrap()
}

fn versioned_entries(
    name: &str,
    generation: u32,
    config_version: &str,
    body_version: &str,
) -> Vec<Format15Element> {
    let versions = format!(
        "{{1,4,\"\",00000000-0000-0000-0000-{generation:012},\"{CONFIG}\",{config_version},\"{OPAQUE}\",{FIRST_VERSION},\"{SECOND_OPAQUE}\",{body_version}}}"
    );
    let mut elements = canonical_configuration_entries(name);
    elements.extend([
        packed(OPAQUE, "unrecognized unchanged clean-room body"),
        packed("versions", &versions),
    ]);
    elements
}

fn run(input: &Path, tree: &Path, profile: &str, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "export"])
        .arg(input)
        .arg(tree)
        .args(["--source-version", profile])
        .args(flags)
        .env("PATH", "")
        .output()
        .unwrap()
}

fn success(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["ok"], true, "{report}");
    report
}

fn refused(output: Output, expected_name: &str) -> Value {
    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "a refusal must not emit a success report"
    );
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(report["command"], "export");
    assert_eq!(report["ok"], false, "{report}");
    let storage = &report["export"]["storage"];
    let count = storage["opaque"].as_u64().unwrap();
    assert!(count > 0, "{report}");
    let entries = storage["entries"].as_array().unwrap();
    let entry = entries
        .iter()
        .find(|entry| entry["logical_name"] == expected_name)
        .unwrap();
    assert_eq!(entry["disposition"], "opaque", "{entry}");
    assert!(!entry["message"].as_str().unwrap().is_empty(), "{entry}");
    assert!(
        report["errors"].as_array().unwrap().iter().any(|error| {
            error["code"] == "opaque_export_refused"
                && error["message"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("{count} opaque"))
        }),
        "{report}"
    );
    report
}

fn indexed(input: &Path, tree: &Path, profile: &str) {
    success(run(input, tree, profile, &["--index"]));
    assert!(tree.join(".ibcmd/index.tsv").is_file());
    fs::create_dir(tree.join(".git")).unwrap();
    fs::write(
        tree.join(".git/config"),
        "retained user repository metadata",
    )
    .unwrap();
    fs::create_dir(tree.join(".user")).unwrap();
    fs::write(tree.join(".user/notes.txt"), "retained unindexed user file").unwrap();
}

// An older exporter could index just Configuration.xml even with both
// companions missing. Reproduce that index without asking the current
// exporter to accept an incomplete snapshot.
fn legacy_indexed(input: &Path, tree: &Path, profile: &str, versioned: bool) {
    use sha2::{Digest, Sha256};

    let seed = tree.with_extension("seed.cf");
    fs::write(&seed, archive("OfflineDemo", false)).unwrap();
    indexed(&seed, tree, profile);
    let path = tree.join(".ibcmd/index.tsv");
    let index = fs::read_to_string(&path).unwrap();
    let digest = Sha256::digest(fs::read(input).unwrap());
    let mut text = format!("# ibcmd-rs tree index 2\nbase\t{digest:x}\n");
    for line in index.lines().skip(2) {
        text.push_str(line);
        text.push('\n');
        if versioned && line.starts_with("written\t") {
            let version = format!("{}00000000", FIRST_VERSION.replace('-', ""));
            for id in [CONFIG, OPAQUE, SECOND_OPAQUE] {
                text.push_str(&format!("version\t{id}\t{version}\n"));
            }
        }
    }
    fs::write(path, text).unwrap();
}

#[test]
fn a_snapshot_requires_an_inventory_even_without_strict_mode() {
    let temp = TempDirectory::new();
    let input = temp.0.join("snapshot.cf");
    let tree = temp.0.join("tree");
    fs::write(&input, archive("OfflineDemo", false)).unwrap();
    indexed(&input, &tree, "2.20");
    let before = common::files(&tree);
    let incomplete = Format15Document::new(7, canonical_configuration_entries("OfflineDemo"));
    for (bytes, service, reason) in [
        (
            write_format15_to_vec(&incomplete).unwrap(),
            "root",
            "versions",
        ),
        (
            versioned_archive("OfflineDemo", 1, FIRST_VERSION, FIRST_VERSION),
            "versions",
            OPAQUE,
        ),
    ] {
        fs::write(&input, bytes).unwrap();
        let output = run(&input, &tree, "2.20", &["--overwrite", "--index"]);
        assert_eq!(output.status.code(), Some(2));
        let report: Value = serde_json::from_slice(&output.stderr).unwrap();
        let entries = report["export"]["storage"]["entries"].as_array().unwrap();
        let row = entries
            .iter()
            .find(|e| e["logical_name"] == service)
            .unwrap();
        assert_eq!(row["disposition"], "failed");
        let message = row["message"].as_str().unwrap();
        assert!(
            message.contains("ConfigDumpInfo.xml") && message.contains(reason),
            "{message}"
        );
        assert_eq!(common::files(&tree), before);
    }
}

#[test]
fn known_only_strict_export_publishes_an_index_in_both_profiles() {
    let temp = TempDirectory::new();
    let input = temp.0.join("known.cf");
    fs::write(&input, archive("OfflineDemo", false)).unwrap();
    for profile in ["2.20", "2.21"] {
        let tree = temp.0.join(profile);
        let report = success(run(
            &input,
            &tree,
            profile,
            &["--fail-on-opaque", "--index"],
        ));
        assert_eq!(report["export"]["storage"]["opaque"], 0);
        assert_eq!(report["export"]["storage"]["failed"], 0);
        assert_eq!(report["export"]["storage"]["supported"], 1);
        assert!(
            fs::read_to_string(tree.join("Configuration.xml"))
                .unwrap()
                .contains("<Name>OfflineDemo</Name>")
        );
        assert!(tree.join(".ibcmd/index.tsv").is_file());
    }
}

#[test]
fn unrecognized_body_warns_by_default_and_fails_in_strict_mode() {
    let temp = TempDirectory::new();
    let input = temp.0.join("opaque.cf");
    fs::write(&input, archive("OfflineDemo", true)).unwrap();
    for profile in ["2.20", "2.21", "2.22"] {
        let tree = temp.0.join(profile);
        let output = run(&input, &tree, profile, &["--index"]);
        let warning = String::from_utf8_lossy(&output.stderr);
        assert!(warning.contains("warning") && warning.contains(OPAQUE));
        let report = success(output);
        let storage = &report["export"]["storage"];
        assert_eq!(storage["known_no_file"], 0);
        let row = &storage["entries"][1];
        let message = row["message"].as_str().unwrap();
        for token in [OPAQUE, "kind=unknown", "name=unknown"] {
            assert!(message.contains(token), "{message}");
        }
        assert_eq!(row["warning"], "unknown_storage_row");
        assert!(tree.join(".ibcmd/index.tsv").is_file());
    }
    let strict = refused(
        run(
            &input,
            &temp.0.join("strict"),
            "2.20",
            &["--fail-on-opaque"],
        ),
        OPAQUE,
    );
    assert_eq!(strict["export"]["storage"]["opaque"], 1);
    assert_eq!(strict["export"]["storage"]["logical_entries"], 2);
}

#[test]
fn external_objects_warn_about_unknown_rows_and_protect_strict_overwrites() {
    use ibcmd_core::artifact::StorageProfileId;
    use ibcmd_module_blob::deflate_raw;

    let temp = TempDirectory::new();
    for (folder, extension) in [("test_processor", "epf"), ("test_report", "erf")] {
        let fixture = common::fixture(folder);
        let file = fs::File::open(fixture.join(format!("input.{extension}"))).unwrap();
        let archive = ibcmd_cf::archive::decode_packed_archive(
            file,
            ResourceLimits::default(),
            StorageProfileId::parse("storage:cf-cli").unwrap(),
        )
        .unwrap();
        let mut entries = archive
            .entries()
            .iter()
            .filter(|entry| entry.name() != "versions")
            .map(|entry| (entry.name().to_owned(), entry.payload().to_vec()))
            .collect::<Vec<_>>();
        entries.push((OPAQUE.to_owned(), deflate_raw(b"unknown").unwrap()));
        let names = entries
            .iter()
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>();
        let inventory = ibcmd_rs::metadata_model::root::versions_row(&names, || {
            uuid::Uuid::new_v4().to_string()
        });
        entries.push(("versions".to_owned(), deflate_raw(&inventory).unwrap()));
        let elements = entries
            .into_iter()
            .map(|(name, data)| Format15Element::named(&name, Some(data)))
            .collect();
        let input = temp.0.join(format!("unknown.{extension}"));
        fs::write(
            &input,
            write_format15_to_vec(&Format15Document::new(7, elements)).unwrap(),
        )
        .unwrap();
        let tree = temp.0.join(extension);
        fs::create_dir(&tree).unwrap();
        fs::write(tree.join("old"), "old").unwrap();
        let output = run(&input, &tree, "2.20", &["--overwrite"]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(OPAQUE) && stderr.contains("warning"),
            "{stderr}"
        );
        let report = success(output);
        let rows = report["export"]["storage"]["entries"].as_array().unwrap();
        let extra = rows
            .iter()
            .find(|row| row["logical_name"] == OPAQUE)
            .unwrap();
        assert_eq!(extra["warning"], "unknown_storage_row");
        common::assert_tree_eq(&fixture.join("expected"), &tree);
        fs::write(tree.join("keep"), "original").unwrap();
        let before = common::files(&tree);
        refused(
            run(&input, &tree, "2.20", &["--overwrite", "--fail-on-opaque"]),
            OPAQUE,
        );
        assert_eq!(common::files(&tree), before);
    }
}

#[test]
fn an_unrouted_companion_names_its_declared_owner() {
    let temp = TempDirectory::new();
    let input = temp.0.join("body.cf");
    let id = format!("{CONFIG}.unexpected");
    let elements = vec![configuration("Demo"), packed(&id, "unknown")];
    let bytes = write_format15_to_vec(&Format15Document::new(7, elements)).unwrap();
    fs::write(&input, bytes).unwrap();
    let report = success(run(&input, &temp.0.join("tree"), "2.20", &[]));
    assert_eq!(
        report["export"]["storage"]["entries"][1]["warning"],
        "unknown_storage_row"
    );
    let message = report["export"]["storage"]["entries"][1]["message"]
        .as_str()
        .unwrap();
    assert!(message.contains("kind=Configuration"), "{message}");
    assert!(message.contains("name=Configuration.Demo"), "{message}");
}

#[test]
fn an_empty_root_roster_omits_common_templates_and_warns_about_other_orphans() {
    let temp = TempDirectory::new();
    let input = temp.0.join("orphan.cf");
    let tree = temp.0.join("tree");
    let template = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let module = "cccccccc-cccc-4ccc-8ccc-cccccccccccc";
    let header = |id: &str| {
        format!(
            r#"{{3,{{1,0,{id}}},"Detached",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0}}"#
        )
    };
    let elements = vec![
        configuration("Demo"),
        packed(template, &format!("{{1,{{4,{},4}},0}}", header(template))),
        packed(&format!("{template}.0"), "unused"),
        packed(&format!("{template}.1"), "unused"),
        packed(
            module,
            &format!("{{1,{{12,{},1,1,1,0,0,1,0,0}},0}}", header(module)),
        ),
    ];
    fs::write(
        &input,
        write_format15_to_vec(&Format15Document::new(7, elements)).unwrap(),
    )
    .unwrap();
    let output = run(&input, &tree, "2.20", &[]);
    let warning = String::from_utf8_lossy(&output.stderr);
    assert!(
        warning.contains(module) && warning.contains("CommonModule"),
        "{warning}"
    );
    let report = success(output);
    let storage = &report["export"]["storage"];
    assert_eq!(storage["known_no_file"], 3);
    for row in &storage["entries"].as_array().unwrap()[1..4] {
        assert_eq!(row["no_file_kind"], "OrphanCommonTemplate");
        assert_eq!(row["outputs"], serde_json::json!([]));
    }
    assert_eq!(storage["entries"][4]["warning"], "orphan_descriptor");
    assert!(!tree.join("CommonTemplates").exists());
    assert!(tree.join("Configuration.xml").is_file());
}

fn check_storage_warning(dir: &Path, entries: Vec<Format15Element>, id: &str, code: &str) {
    use crate::export_base_sync::{rows_of, run_dump};

    let input = dir.join("snapshot.cf");
    let rows = dir.join("rows");
    let tree = dir.join("streamed");
    fs::write(
        &input,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
    let report = success(run(&input, &dir.join("cf"), "2.20", &[]));
    let entry = report["export"]["storage"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["logical_name"] == id)
        .unwrap();
    assert_eq!(entry["warning"], code, "{entry}");
    assert_eq!(entry["outputs"], serde_json::json!([]));
    refused(
        run(&input, &dir.join("strict"), "2.20", &["--fail-on-opaque"]),
        id,
    );

    rows_of(&input, &rows);
    let base = tree.join("ConfigDumpInfo.xml");
    for flags in [
        vec![],
        vec!["--base".as_ref(), base.as_os_str(), "--sync".as_ref()],
    ] {
        let output = run_dump(&rows, &tree, &flags);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert!(
            stderr
                .lines()
                .any(|line| line.contains(id) && line.contains(code)),
            "{stderr}"
        );
        assert!(tree.join("Configuration.xml").is_file());
    }
}

#[test]
fn a_removed_form_with_a_module_and_withheld_xml_writes_neither_file() {
    let temp = TempDirectory::new();
    let owner = "5b6f3a52-0c0e-4d0b-9d49-3f7f2f8e1a21";
    let body = format!("{owner}.0");
    let fixture = temp.0.join("fixture");
    crate::export_base_sync::rows_of(&common::fixture("export_notes/withheld_form.cf"), &fixture);
    // Keep the exact descriptor and body, but give them an empty root roster.
    let mut entries = canonical_configuration_entries("Demo");
    for id in [owner, body.as_str()] {
        let payload = fs::read(fixture.join(format!("{id}__part0.bin"))).unwrap();
        entries.push(Format15Element::named(id, Some(payload)));
    }
    entries.push(packed(
        "versions",
        &format!(
            r#"{{1,2,"",{NEXT_VERSION},"{CONFIG}",{FIRST_VERSION},"{owner}",{FIRST_VERSION},"{body}",{FIRST_VERSION}}}"#
        ),
    ));
    check_storage_warning(&temp.0, entries, &body, "orphan_descriptor");
    for tree in ["cf", "streamed"] {
        assert!(!temp.0.join(tree).join("CommonForms").exists());
    }
}

#[test]
fn a_removed_module_cannot_block_its_same_named_replacement() {
    use ibcmd_rs::metadata_model::index::ObjectEntry;

    let live = "20000000-0000-4000-8000-000000000001";
    let stale = "10000000-0000-4000-8000-000000000002";
    let name = "CommonModule.Portable";
    let path = Path::new("CommonModules/Portable.xml");
    let mut context = DescriptorContext::standalone("2.20");
    context
        .index
        .objects_by_uuid
        .insert(live.into(), name.into());
    context.index.objects.insert(
        name.into(),
        ObjectEntry {
            kind: "CommonModule".into(),
            name: "Portable".into(),
            uuid: live.into(),
            full_name: name.into(),
            path: path.into(),
        },
    );
    let descriptor = compile_descriptor(
        "CommonModule",
        path,
        include_bytes!(
            "fixtures/bootstrap/8.3.27.1989/xcf-2.20/minimal/CommonModules/Portable.xml"
        ),
        &context,
    )
    .unwrap();
    let descriptor = std::str::from_utf8(&descriptor).unwrap();
    let root = crate::cf_ordinary_empty_families::configuration_record(
        CONFIG,
        "Demo",
        "<CommonModule>Portable</CommonModule>",
        context.index,
    );
    // A stale pair can also be inside the counted prefix of the inventory.
    for count in [4, 6] {
        let temp = TempDirectory::new();
        let mut entries = configuration_entries_with("Demo", |_| root.clone());
        entries.push(packed(live, descriptor));
        entries.push(packed(&format!("{live}.0"), "\u{feff}// live\r\n"));
        entries.push(packed(stale, &descriptor.replace(live, stale)));
        let body = format!("{stale}.0");
        entries.push(packed(&body, "\u{feff}// stale\r\n"));
        entries.push(packed(
            "versions",
            &format!(
                r#"{{1,{count},"",{NEXT_VERSION},"{CONFIG}",{FIRST_VERSION},"{live}",{FIRST_VERSION},"{live}.0",{FIRST_VERSION},"{stale}",{FIRST_VERSION},"{body}",{FIRST_VERSION}}}"#
            ),
        ));
        check_storage_warning(&temp.0, entries, &body, "orphan_descriptor");
        let input = temp.0.join("snapshot.cf");
        let indexed_tree = temp.0.join("indexed");
        indexed(&input, &indexed_tree, "2.20");
        assert_same_file_unchanged(&input, &indexed_tree);
        for tree in ["cf", "streamed"] {
            let tree = temp.0.join(tree);
            assert!(tree.join(path).is_file());
            let module =
                fs::read_to_string(tree.join("CommonModules/Portable/Ext/Module.bsl")).unwrap();
            assert!(module.contains("// live") && !module.contains("// stale"));
            let inventory = fs::read_to_string(tree.join("ConfigDumpInfo.xml")).unwrap();
            assert!(inventory.contains(live) && !inventory.contains(stale));
        }
    }
}

#[test]
fn an_unreadable_interface_of_a_removed_subsystem_only_warns() {
    let temp = TempDirectory::new();
    let owner = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let body = format!("{owner}.1");
    let descriptor = compile_descriptor(
        "Subsystem",
        Path::new("Subsystems/Detached.xml"),
        format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20">
            <Subsystem uuid="{owner}"><Properties><Name>Detached</Name><Synonym/><Comment/>
            <IncludeHelpInContents>false</IncludeHelpInContents><IncludeInCommandInterface>true</IncludeInCommandInterface>
            <UseOneCommand>false</UseOneCommand><Explanation/><Picture/><Content/></Properties>
            <ChildObjects/></Subsystem></MetaDataObject>"#
        )
        .as_bytes(),
        &DescriptorContext::standalone("2.20"),
    )
    .unwrap();
    let mut entries = canonical_configuration_entries("Demo");
    entries.push(packed(owner, std::str::from_utf8(&descriptor).unwrap()));
    entries.push(packed(&body, "{8,0}"));
    entries.push(packed(
        "versions",
        &format!(
            r#"{{1,2,"",{NEXT_VERSION},"{CONFIG}",{FIRST_VERSION},"{owner}",{FIRST_VERSION},"{body}",{FIRST_VERSION}}}"#
        ),
    ));
    check_storage_warning(&temp.0, entries, &body, "orphan_descriptor");
}

// First contained object of the generated root (the properties section).
const GROUP: &str = "aaaaaaaa-aaaa-4aaa-8aaa-000000000101";
const INTERFACE: &str = r#"{7,1,1,{0},{0,{0,{"B",1},0}},0,0,0,0,0}"#;

#[test]
fn paired_leftovers_cannot_claim_the_root_interface_or_module() {
    let stale = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    for (suffix, companion, live, leftover, file) in [
        (
            "9",
            "5",
            INTERFACE,
            INTERFACE,
            "MainSectionCommandInterface.xml",
        ),
        (
            "0",
            "1",
            "\u{feff}// live\r\n",
            "\u{feff}// stale\r\n",
            "OrdinaryApplicationModule.bsl",
        ),
    ] {
        let temp = TempDirectory::new();
        let id = format!("{GROUP}.{suffix}");
        let other = format!("{stale}.{suffix}");
        let extra = format!("{stale}.{companion}");
        let mut entries = canonical_configuration_entries("Demo");
        entries.push(packed(&id, live));
        entries.push(packed(&other, leftover));
        entries.push(packed(&extra, "unused"));
        entries.push(packed(
            "versions",
            &format!(
                r#"{{1,3,"",{NEXT_VERSION},"{CONFIG}",{FIRST_VERSION},"{id}",{FIRST_VERSION},"{other}",{NEXT_VERSION},"{extra}",{NEXT_VERSION}}}"#
            ),
        ));
        check_storage_warning(&temp.0, entries, &other, "unknown_storage_row");
        for tree in ["cf", "streamed"] {
            let ext = temp.0.join(tree).join("Ext");
            let text = fs::read_to_string(ext.join(file)).unwrap();
            assert!(suffix != "0" || text.contains("// live"), "{text}");
            assert!(!ext.join("Help.xml").exists());
            assert!(!ext.join("ExternalConnectionModule.bsl").exists());
        }
    }
}

#[test]
fn uncounted_rows_cannot_claim_the_root_interfaces() {
    for (group, suffix, file) in [
        (GROUP, "9", "MainSectionCommandInterface"),
        (GROUP, "a", "CommandInterface"),
        (
            "00000000-0000-0000-0000-000000000002",
            "a",
            "CommandInterface",
        ),
    ] {
        for stale in ["{8,0}", INTERFACE] {
            let temp = TempDirectory::new();
            let id = format!("{group}.{suffix}");
            let other = format!("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb.{suffix}");
            let mut entries = canonical_configuration_entries("Demo");
            entries.push(packed(&id, INTERFACE));
            entries.push(packed(&other, stale));
            entries.push(packed(
                "versions",
                &format!(
                    r#"{{1,3,"",{NEXT_VERSION},"{CONFIG}",{FIRST_VERSION},"{id}",{FIRST_VERSION},"{other}",{NEXT_VERSION}}}"#
                ),
            ));
            check_storage_warning(&temp.0, entries, &other, "unknown_storage_row");
            let path = format!("Ext/{file}.xml");
            assert_eq!(
                fs::read(temp.0.join("streamed").join(&path)).unwrap(),
                fs::read(temp.0.join("cf").join(&path)).unwrap()
            );
        }
    }
}

fn root_body_archive(id: &str, body: &str, stamp: &str) -> Vec<u8> {
    let mut entries = canonical_configuration_entries("Demo");
    entries.push(packed(id, body));
    entries.push(packed(
        "versions",
        &format!(r#"{{1,3,"",{stamp},"{CONFIG}",{FIRST_VERSION},"{id}",{stamp}}}"#),
    ));
    write_format15_to_vec(&Format15Document::new(7, entries)).unwrap()
}

#[test]
fn empty_help_removes_the_indexed_help_on_update_overwrite_and_sync() {
    use crate::export_base_sync::{rows_of, run_dump};

    let temp = TempDirectory::new();
    let id = format!("{GROUP}.3");
    let old = temp.0.join("old.cf");
    let new = temp.0.join("new.cf");
    let page = r#"{5,1,"ru",{#base64:PGgxPkZvcm08L2gxPg==},1,"shot.png",1,{#base64:iVBORw0KGgo=}}"#;
    fs::write(&old, root_body_archive(&id, page, FIRST_VERSION)).unwrap();
    fs::write(
        &new,
        root_body_archive(&id, "\u{feff}{5,0,0}", NEXT_VERSION),
    )
    .unwrap();
    let check = |tree: &Path| {
        assert!(!tree.join("Ext/Help.xml").exists());
        assert!(!tree.join("Ext/Help/ru.html").exists());
        let info = fs::read_to_string(tree.join("ConfigDumpInfo.xml")).unwrap();
        assert!(info.contains(&id) && info.contains(".Help"), "{info}");
    };
    for flag in ["--update", "--overwrite"] {
        let tree = temp.0.join(flag);
        success(run(&old, &tree, "2.20", &["--index"]));
        assert!(tree.join("Ext/Help.xml").is_file());
        assert!(tree.join("Ext/Help/ru.html").is_file());
        let attachment = tree.join("Ext/Help/_files/shot.png");
        assert!(attachment.is_file());
        let report = success(run(&new, &tree, "2.20", &[flag]));
        assert!(!attachment.exists());
        if flag == "--update" {
            assert_eq!(report["update"]["mode"], "incremental", "{report}");
        }
        let entry = report["export"]["storage"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["logical_name"] == id)
            .unwrap();
        assert_eq!(entry["disposition"], "supported");
        assert_eq!(entry["outputs"], serde_json::json!([]));
        assert_eq!(entry["no_file_kind"], "EmptyHelp");
        assert!(entry["message"].as_str().unwrap().contains("no pages"));
        check(&tree);
    }

    let rows = temp.0.join("rows");
    let tree = temp.0.join("streamed");
    rows_of(&old, &rows);
    let first = run_dump(&rows, &tree, &[]);
    assert!(first.status.success(), "{first:?}");
    assert!(tree.join("Ext/Help.xml").is_file());
    rows_of(&new, &rows);
    let base = tree.join("ConfigDumpInfo.xml");
    let sync = run_dump(
        &rows,
        &tree,
        &["--base".as_ref(), base.as_os_str(), "--sync".as_ref()],
    );
    assert!(sync.status.success(), "{sync:?}");
    check(&tree);
}

#[test]
fn strict_export_accepts_only_the_exact_empty_help_record() {
    let temp = TempDirectory::new();
    let input = temp.0.join("help.cf");
    let id = format!("{GROUP}.3");
    for (i, body) in [
        "\u{feff}{5,0,0}",
        "{5,0,0}",
        "\u{feff}",
        "\u{feff}{5,0,1}",
        "\u{feff}{5,0,0} ",
        "\u{feff}{5,0,0,0}",
    ]
    .iter()
    .enumerate()
    {
        let entries = vec![configuration("Demo"), packed(&id, body)];
        fs::write(
            &input,
            write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
        )
        .unwrap();
        let tree = temp.0.join(i.to_string());
        let output = run(&input, &tree, "2.20", &["--fail-on-opaque"]);
        if i == 0 {
            let report = success(output);
            assert_eq!(report["export"]["storage"]["known_no_file"], 1);
            assert!(!tree.join("Ext/Help.xml").exists());
        } else {
            assert_eq!(output.status.code(), Some(2), "{body}");
            let report: Value = serde_json::from_slice(&output.stderr).unwrap();
            assert_eq!(report["export"]["storage"]["failed"], 1, "{report}");
        }
    }
}

#[test]
fn root_interface_fixture_accepts_a_role_visibility_override() {
    // The fallback reader recognizes the common flag even inside a
    // malformed wrapper. Only a counted visibility list preserves a role.
    let temp = TempDirectory::new();
    let input = temp.0.join("role.cf");
    let tree = temp.0.join("tree");
    let role = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let body = INTERFACE.replace(r#"{"B",1},0"#, &format!(r#"{{"B",1}},1,{role},{{"B",0}}"#));
    fs::write(
        &input,
        root_body_archive(&format!("{GROUP}.a"), &body, FIRST_VERSION),
    )
    .unwrap();
    success(run(&input, &tree, "2.20", &[]));
    let xml = fs::read_to_string(tree.join("Ext/CommandInterface.xml")).unwrap();
    assert!(
        xml.contains(&format!(r#"<xr:Value name="{role}">false</xr:Value>"#)),
        "{xml}"
    );
}

#[test]
fn unreadable_root_interfaces_preserve_the_index_and_the_existing_file() {
    let temp = TempDirectory::new();
    let input = temp.0.join("interface.cf");
    for (group, suffix, file) in [
        (GROUP, "9", "MainSectionCommandInterface"),
        (GROUP, "a", "CommandInterface"),
        (
            "00000000-0000-0000-0000-000000000002",
            "a",
            "CommandInterface",
        ),
    ] {
        let id = format!("{group}.{suffix}");
        let tree = temp.0.join(&id);
        fs::write(&input, root_body_archive(&id, INTERFACE, FIRST_VERSION)).unwrap();
        success(run(&input, &tree, "2.20", &["--index"]));
        assert!(tree.join(format!("Ext/{file}.xml")).is_file());
        let before = common::files(&tree);
        fs::write(&input, root_body_archive(&id, "{8,0}", NEXT_VERSION)).unwrap();
        for flag in ["--overwrite", "--update"] {
            let output = run(&input, &tree, "2.20", &[flag]);
            assert!(!output.status.success());
            let error = String::from_utf8_lossy(&output.stderr);
            for token in [
                id.clone(),
                format!("Ext/{file}.xml"),
                "kind=Configuration name=Configuration.Demo".to_owned(),
            ] {
                assert!(error.contains(&token), "{error}");
            }
            assert_eq!(common::files(&tree), before);
        }
        fs::write(
            &input,
            root_body_archive(&id, "{7,0,0,0,0,0,0}", NEXT_VERSION),
        )
        .unwrap();
        let updated = success(run(&input, &tree, "2.20", &["--update"]));
        assert_eq!(updated["update"]["mode"], "incremental", "{updated}");
        assert!(!tree.join(format!("Ext/{file}.xml")).exists());
    }
}

#[test]
fn a_declared_descriptor_with_no_file_blocks_overwrite() {
    use ibcmd_rs::metadata_model::index::ObjectEntry;

    let temp = TempDirectory::new();
    let input = temp.0.join("declared.cf");
    let tree = temp.0.join("tree");
    let id = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";
    let name = "CommonModule.Required";
    let mut index = ConfigIndex::default();
    index.objects_by_uuid.insert(id.into(), name.into());
    index.objects.insert(
        name.into(),
        ObjectEntry {
            kind: "CommonModule".into(),
            name: "Required".into(),
            uuid: id.into(),
            full_name: name.into(),
            path: "CommonModules/Required.xml".into(),
        },
    );
    let root = crate::cf_ordinary_empty_families::configuration_record(
        CONFIG,
        "Demo",
        "<CommonModule>Required</CommonModule>",
        index,
    );
    let elements = vec![
        packed(CONFIG, std::str::from_utf8(&root).unwrap()),
        packed(id, "malformed"),
    ];
    fs::write(
        &input,
        write_format15_to_vec(&Format15Document::new(7, elements)).unwrap(),
    )
    .unwrap();
    fs::create_dir(&tree).unwrap();
    fs::write(tree.join("keep"), "original").unwrap();
    let output = run(&input, &tree, "2.20", &["--overwrite", "--index"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains(id));
    assert_eq!(fs::read_to_string(tree.join("keep")).unwrap(), "original");
    assert!(!tree.join(".ibcmd/index.tsv").exists());
}

#[test]
fn strict_refusal_does_not_publish_a_new_index() {
    let temp = TempDirectory::new();
    let input = temp.0.join("opaque.cf");
    let tree = temp.0.join("tree");
    fs::write(&input, archive("OfflineDemo", true)).unwrap();
    refused(
        run(&input, &tree, "2.21", &["--index", "--fail-on-opaque"]),
        OPAQUE,
    );
    assert!(!tree.join(".ibcmd/index.tsv").exists());
    assert!(tree.join("Configuration.xml").is_file());
}

#[test]
fn same_file_update_cannot_skip_strict_accounting_or_change_the_existing_tree() {
    let temp = TempDirectory::new();
    let input = temp.0.join("opaque.cf");
    let tree = temp.0.join("tree");
    fs::write(&input, archive("OfflineDemo", true)).unwrap();
    legacy_indexed(&input, &tree, "2.20", false);
    let default = success(run(&input, &tree, "2.20", &["--update"]));
    assert_eq!(default["update"]["mode"], "full");
    assert_eq!(
        default["export"]["storage"]["entries"][1]["warning"],
        "unknown_storage_row"
    );
    let before = common::files(&tree);
    let strict = refused(
        run(&input, &tree, "2.20", &["--update", "--fail-on-opaque"]),
        OPAQUE,
    );
    assert_eq!(strict["update"]["mode"], "full");
    assert_eq!(strict["export"]["storage"]["logical_entries"], 2);
    assert_eq!(
        common::files(&tree),
        before,
        "including index, .git and unindexed files"
    );
}

#[test]
fn deletion_history_is_a_service_row_even_with_multiple_entries() {
    let temp = TempDirectory::new();
    let input = temp.0.join("history.cf");
    let tree = temp.0.join("output");
    let mut entries = canonical_configuration_entries("Demo");
    entries.push(packed(
        "versions",
        &format!(r#"{{1,2,"",{FIRST_VERSION},"{CONFIG}",{NEXT_VERSION}}}"#),
    ));
    entries.push(packed("deleted", r#"2,"old.0",0,"removed",1"#));
    let bytes = write_format15_to_vec(&Format15Document::new(7, entries)).unwrap();
    fs::write(&input, bytes).unwrap();
    let report = success(run(&input, &tree, "2.20", &["--index"]));
    let storage = &report["export"]["storage"];
    assert_eq!(storage["known_no_file"], 4);
    assert_eq!(storage["entries"][4]["no_file_kind"], "DeletionList");
    assert!(tree.join("ConfigDumpInfo.xml").is_file());
    assert!(tree.join(".ibcmd/index.tsv").is_file());
}

#[test]
fn dynamic_aliases_are_counted_without_rendering_a_second_generation() {
    let temp = TempDirectory::new();
    let input = temp.0.join("history.cf");
    let tree = temp.0.join("output");
    let mut entries = canonical_configuration_entries("Demo");
    entries.push(packed(
        "versions",
        &format!(r#"{{1,2,"",{FIRST_VERSION},"{CONFIG}",{NEXT_VERSION}}}"#),
    ));
    let alias = format!("{CONFIG}_dynupdate_{FIRST_VERSION}");
    let body = format!("{alias}.4");
    entries.push(packed(&alias, "old descriptor"));
    entries.push(packed(&body, "old parent list"));
    let bytes = write_format15_to_vec(&Format15Document::new(7, entries)).unwrap();
    fs::write(&input, bytes).unwrap();
    let report = success(run(&input, &tree, "2.20", &["--index"]));
    let storage = &report["export"]["storage"];
    assert_eq!(storage["logical_entries"], 6);
    assert_eq!(storage["known_no_file"], 5);
    for name in [alias, body] {
        let row = storage["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["logical_name"] == name)
            .unwrap();
        assert_eq!(row["no_file_kind"], "DynamicUpdateAlias");
        assert_eq!(row["outputs"], serde_json::json!([]));
    }
    assert!(tree.join("ConfigDumpInfo.xml").is_file());
    assert!(!tree.join("Ext/ParentConfigurations.bin").exists());
}

fn vendor_archive(second_name: &str, items: &str) -> Vec<u8> {
    vendor_archive_with_bodies(
        second_name,
        items,
        &[(NEXT_VERSION, "second body"), (FIRST_VERSION, "first body")],
    )
}

fn vendor_archive_with_bodies(second_name: &str, items: &str, bodies: &[(&str, &str)]) -> Vec<u8> {
    let mut entries = vec![configuration("Demo")];
    let list = format!(
        r#"{{6,0,2,{FIRST_VERSION},0,{CONFIG},"1","A, Inc.","First",1,{items},{NEXT_VERSION},0,{CONFIG},"2","B","{second_name}",0,0,0,0,1,0,0,0,1,0,1,0,1,1,1,1}}"#
    );
    entries.push(packed("00000000-0000-0000-0000-000000000002.4", &list));
    for &(id, content) in bodies {
        let inner = packed(id, content).data.unwrap();
        let outer = encode_payload(
            PayloadEncoding::RawDeflate,
            &inner,
            ResourceLimits::default(),
        )
        .unwrap();
        entries.push(Format15Element::named(
            &format!("{CONFIG}.{id}"),
            Some(outer),
        ));
    }
    write_format15_to_vec(&Format15Document::new(7, entries)).unwrap()
}

#[test]
fn vendor_names_follow_supplier_ids_across_counted_items() {
    let temp = TempDirectory::new();
    let input = temp.0.join("vendors.cf");
    let tree = temp.0.join("tree");
    fs::write(
        &input,
        vendor_archive("Second", &format!("1,-1,{CONFIG},{CONFIG}")),
    )
    .unwrap();
    let report = success(run(&input, &tree, "2.20", &["--fail-on-opaque"]));
    assert_eq!(report["export"]["storage"]["opaque"], 0);
    for (name, body) in [("First", "first body"), ("Second", "second body")] {
        let file = tree.join(format!("Ext/ParentConfigurations/{name}.cf"));
        assert_eq!(fs::read_to_string(file).unwrap(), body);
    }
}

#[test]
fn exported_suppliers_round_trip_through_base_free_import() {
    let temp = TempDirectory::new();
    let input = temp.0.join("suppliers.cf");
    let tree = temp.0.join("tree");
    fs::write(
        &input,
        vendor_archive("Second", &format!("1,-1,{CONFIG},{CONFIG}")),
    )
    .unwrap();
    success(run(&input, &tree, "2.20", &[]));
    let rebuilt = temp.0.join("rebuilt.cf");
    let result = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .args(["cf", "bootstrap", "--base-free", "--platform", "8.3.27"])
        .arg(&tree)
        .arg(&rebuilt)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let second = temp.0.join("second");
    let report = success(run(&rebuilt, &second, "2.20", &[]));
    let rows = report["export"]["storage"]["entries"].as_array().unwrap();
    for (id, name) in [(FIRST_VERSION, "First"), (NEXT_VERSION, "Second")] {
        let key = format!("{CONFIG}.{id}");
        let row = rows.iter().find(|row| row["logical_name"] == key).unwrap();
        let path = format!("Ext/ParentConfigurations/{name}.cf");
        assert_eq!(row["outputs"][0], path);
        assert_eq!(
            fs::read(tree.join(&path)).unwrap(),
            fs::read(second.join(&path)).unwrap()
        );
    }
    let list = "Ext/ParentConfigurations.bin";
    assert_eq!(
        fs::read(tree.join(list)).unwrap(),
        fs::read(second.join(list)).unwrap()
    );
}

#[test]
fn an_absent_supplier_body_does_not_hide_the_available_supplier() {
    let temp = TempDirectory::new();
    let input = temp.0.join("partial.cf");
    let tree = temp.0.join("tree");
    fs::write(
        &input,
        vendor_archive_with_bodies(
            "Second",
            &format!("1,-1,{CONFIG},{CONFIG}"),
            &[(FIRST_VERSION, "first body")],
        ),
    )
    .unwrap();
    let report = success(run(&input, &tree, "2.20", &[]));
    let rows = report["export"]["storage"]["entries"].as_array().unwrap();
    assert_eq!(rows[1]["warning"], "unresolved_parent_configurations");
    let message = rows[1]["message"].as_str().unwrap();
    assert!(
        message.contains(NEXT_VERSION) && message.contains("Second"),
        "{message}"
    );
    assert!(!message.contains("First"), "{message}");
    assert_eq!(rows[2]["disposition"], "supported");
    assert_eq!(
        fs::read(tree.join("Ext/ParentConfigurations/First.cf")).unwrap(),
        b"first body"
    );
    assert!(!tree.join("Ext/ParentConfigurations/Second.cf").exists());
    let before = common::files(&tree);
    refused(
        run(&input, &tree, "2.20", &["--overwrite", "--fail-on-opaque"]),
        "00000000-0000-0000-0000-000000000002.4",
    );
    assert_eq!(common::files(&tree), before);
}

#[test]
fn unresolved_supplier_lists_warn_and_leave_the_other_files_available() {
    let temp = TempDirectory::new();
    let input = temp.0.join("vendors.cf");
    for (case, name, items) in [
        ("collision", "FIRST", format!("1,-1,{CONFIG},{CONFIG}")),
        ("unsafe", "../outside", format!("1,-1,{CONFIG},{CONFIG}")),
        ("unknown", "Second", "unexpected".to_owned()),
    ] {
        let tree = temp.0.join(case);
        fs::write(&input, vendor_archive(name, &items)).unwrap();
        let output = run(&input, &tree, "2.20", &[]);
        let warning = String::from_utf8_lossy(&output.stderr);
        assert!(
            warning.contains("ParentConfigurations.bin") && warning.contains(FIRST_VERSION),
            "{warning}"
        );
        let report = success(output);
        let entries = report["export"]["storage"]["entries"].as_array().unwrap();
        assert_eq!(entries[1]["warning"], "unresolved_parent_configurations");
        assert_eq!(
            entries[2]["warning"],
            "unresolved_parent_configuration_body"
        );
        assert!(tree.join("Configuration.xml").is_file());
        assert!(tree.join("Ext/ParentConfigurations.bin").is_file());
        assert!(!tree.join("Ext/ParentConfigurations").exists());
        assert!(!tree.join("Ext/outside.cf").exists());
        refused(
            run(&input, &tree, "2.20", &["--overwrite", "--fail-on-opaque"]),
            &format!("{CONFIG}.{FIRST_VERSION}"),
        );
    }
}

#[test]
fn a_service_name_does_not_excuse_a_malformed_deletion_list() {
    let temp = TempDirectory::new();
    let input = temp.0.join("service.cf");
    let tree = temp.0.join("output");
    let mut entries = canonical_configuration_entries("Demo");
    entries.push(packed(
        "versions",
        &format!(r#"{{1,2,"",{FIRST_VERSION},"{CONFIG}",{NEXT_VERSION}}}"#),
    ));
    entries.push(packed("deleted", "1"));
    let bytes = write_format15_to_vec(&Format15Document::new(7, entries)).unwrap();
    fs::write(&input, bytes).unwrap();
    let output = run(&input, &tree, "2.20", &["--index"]);
    assert_eq!(output.status.code(), Some(2));
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    let storage = &report["export"]["storage"];
    assert_eq!(storage["known_no_file"], 3);
    let row = storage["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["logical_name"] == "deleted")
        .unwrap();
    assert_eq!(row["disposition"], "failed");
    assert!(row["message"].as_str().unwrap().contains("id=deleted"));
    assert!(!tree.join(".ibcmd/index.tsv").exists());
}

fn assert_same_file_unchanged(input: &Path, tree: &Path) {
    let report = success(run(input, tree, "2.20", &["--update"]));
    assert_eq!(report["update"]["mode"], "unchanged", "{report}");
}

#[test]
fn unknown_tail_is_omitted_and_an_old_index_refreshes_only_once() {
    let temp = TempDirectory::new();
    let input = temp.0.join("tail.cf");
    let tree = temp.0.join("tree");
    let mut entries = canonical_configuration_entries("Demo");
    entries.push(packed(OPAQUE, "unrecognized clean-room body"));
    entries.push(packed(
        "versions",
        &format!(
            r#"{{1,2,"",{NEXT_VERSION},"{CONFIG}",{FIRST_VERSION},"{OPAQUE}",{FIRST_VERSION}}}"#
        ),
    ));
    fs::write(
        &input,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
    indexed(&input, &tree, "2.20");
    let xml = fs::read_to_string(tree.join("ConfigDumpInfo.xml")).unwrap();
    assert!(!xml.contains(OPAQUE));
    assert_same_file_unchanged(&input, &tree);

    let path = tree.join(".ibcmd/index.tsv");
    let index = fs::read_to_string(&path).unwrap();
    let old = index.replace(&format!("omitted\t{OPAQUE}\n"), "");
    assert_ne!(old, index);
    fs::write(path, old).unwrap();
    let report = success(run(&input, &tree, "2.20", &["--update"]));
    assert_eq!(report["update"]["mode"], "full", "{report}");
    assert_same_file_unchanged(&input, &tree);
}

#[test]
fn update_accepts_a_supplier_body_under_the_configuration_group() {
    let temp = TempDirectory::new();
    let input = temp.0.join("supplier.cf");
    let tree = temp.0.join("tree");
    let list = format!("{GROUP}.4");
    let body = format!("{GROUP}.{NEXT_VERSION}");
    let mut entries = canonical_configuration_entries("Demo");
    entries.push(packed(
        &list,
        &format!(r#"{{6,0,1,{NEXT_VERSION},0,{CONFIG},"1","Vendor","First",0,0,0,0,1,0,0,0,1,0,1,0,1,1,1,1}}"#),
    ));
    let inner = packed(&body, "supplier body").data.unwrap();
    let outer = encode_payload(
        PayloadEncoding::RawDeflate,
        &inner,
        ResourceLimits::default(),
    )
    .unwrap();
    entries.push(Format15Element::named(&body, Some(outer)));
    entries.push(packed(
        "versions",
        &format!(r#"{{1,4,"",{NEXT_VERSION},"{CONFIG}",{FIRST_VERSION},"{list}",{FIRST_VERSION},"{body}",{FIRST_VERSION}}}"#),
    ));
    fs::write(
        &input,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
    indexed(&input, &tree, "2.20");
    assert_eq!(
        fs::read(tree.join("Ext/ParentConfigurations/First.cf")).unwrap(),
        b"supplier body"
    );
    let xml = fs::read_to_string(tree.join("ConfigDumpInfo.xml")).unwrap();
    assert!(xml.contains(&list) && !xml.contains(&body));
    assert_same_file_unchanged(&input, &tree);

    // The body exemption must never cover the supplier list itself.
    assert_missing_row_repaired(&input, &tree, &list);
}

#[test]
fn identical_update_repairs_missing_fileless_help_in_an_old_inventory() {
    let temp = TempDirectory::new();
    let input = temp.0.join("empty.cf");
    let tree = temp.0.join("tree");
    let id = format!("{GROUP}.3");
    fs::write(
        &input,
        root_body_archive(&id, "\u{feff}{5,0,0}", NEXT_VERSION),
    )
    .unwrap();
    indexed(&input, &tree, "2.20");
    assert!(!tree.join("Ext/Help.xml").exists());
    assert_missing_row_repaired(&input, &tree, &id);
}

fn assert_missing_row_repaired(input: &Path, tree: &Path, id: &str) {
    let path = tree.join("ConfigDumpInfo.xml");
    let original = fs::read(&path).unwrap();
    let mut info = ibcmd_xml::config_dump_info::ConfigDumpInfo::parse(&original).unwrap();
    assert!(info.entries.iter().any(|entry| entry.id == id));
    info.entries.retain(|entry| entry.id != id);
    fs::write(&path, info.to_native_bytes().unwrap()).unwrap();

    let report = success(run(input, tree, "2.20", &["--update"]));
    assert_eq!(report["update"]["mode"], "full");
    assert_eq!(fs::read(path).unwrap(), original);
    assert_same_file_unchanged(input, tree);
}

#[test]
fn update_refreshes_the_inventory_when_only_the_count_changed() {
    let temp = TempDirectory::new();
    let tree = temp.0.join("tree");
    let make = |count| {
        let mut entries = canonical_configuration_entries("Demo");
        entries.push(packed(
            "versions",
            &format!(r#"{{1,{count},"",{NEXT_VERSION},"{CONFIG}",{FIRST_VERSION}}}"#),
        ));
        let file = temp.0.join(format!("{count}.cf"));
        let bytes = write_format15_to_vec(&Format15Document::new(7, entries)).unwrap();
        fs::write(&file, bytes).unwrap();
        file
    };
    let full = make(2);
    let short = make(1);
    indexed(&full, &tree, "2.20");
    let path = tree.join("ConfigDumpInfo.xml");
    let original = fs::read(&path).unwrap();
    success(run(&short, &tree, "2.20", &["--update"]));
    let info = fs::read_to_string(&path).unwrap();
    assert!(info.contains(CONFIG) && !info.contains("configVersion="));

    // A previous exporter could have indexed the same CF with no root entry.
    let empty = ibcmd_xml::config_dump_info::ConfigDumpInfo::native(
        ibcmd_xml::config_dump_info::NativeVersion::V2_20,
        Vec::new(),
    );
    fs::write(&path, empty.to_native_bytes().unwrap()).unwrap();
    success(run(&short, &tree, "2.20", &["--update"]));
    assert_eq!(fs::read_to_string(&path).unwrap(), info);
    success(run(&full, &tree, "2.20", &["--update"]));
    assert_eq!(fs::read(path).unwrap(), original);
    assert_eq!(
        fs::read_to_string(tree.join(".user/notes.txt")).unwrap(),
        "retained unindexed user file"
    );

    // 8.5.4 projects a blob stamp for the short row. The raw index
    // stamps still agree, so changing only the count must force a render.
    let modern = temp.0.join("modern");
    indexed(&short, &modern, "2.22");
    let path = modern.join("ConfigDumpInfo.xml");
    let projected = fs::read(&path).unwrap();
    let mut legacy = ibcmd_xml::config_dump_info::ConfigDumpInfo::parse(&projected).unwrap();
    assert!(!legacy.entries[0].config_version.is_empty());
    legacy.entries[0].config_version.clear();
    fs::write(&path, legacy.to_native_bytes().unwrap()).unwrap();
    success(run(&short, &modern, "2.22", &["--update"]));
    assert_eq!(fs::read(&path).unwrap(), projected);
    success(run(&full, &modern, "2.22", &["--update"]));
    let control = temp.0.join("control");
    success(run(&full, &control, "2.22", &[]));
    let counted = fs::read(control.join("ConfigDumpInfo.xml")).unwrap();
    assert_ne!(counted, projected);
    assert_eq!(fs::read(path).unwrap(), counted);
}

#[test]
fn unstored_nil_body_allows_full_export_and_overwrite() {
    let temp = TempDirectory::new();
    let input = temp.0.join("nil.cf");
    let rows = temp.0.join("rows");
    fs::create_dir(&rows).unwrap();
    let mut entries = canonical_configuration_entries("OfflineDemo");
    let versions = format!(
        r#"{{1,3,"",{NEXT_VERSION},"{CONFIG}",{FIRST_VERSION},"{OPAQUE}",00000000-0000-0000-0000-000000000000}}"#
    );
    entries.push(packed("versions", &versions));
    for (name, entry) in ["root", "version", CONFIG, "versions"].iter().zip(&entries) {
        fs::write(
            rows.join(format!("{name}__part0.bin")),
            entry.data.as_ref().unwrap(),
        )
        .unwrap();
    }
    fs::write(
        &input,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
    let cf = temp.0.join("cf");
    let db = temp.0.join("db");
    for flags in [&[][..], &["--overwrite"][..]] {
        let export = success(run(&input, &cf, "2.20", flags));
        let storage = &export["export"]["storage"];
        assert_eq!(storage["known_no_file"], 3);
        for row in storage["entries"].as_array().unwrap() {
            if row["logical_name"] != CONFIG {
                assert!(row["no_file_kind"].is_string(), "{row}");
            }
        }
        let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
            .args(["mssql-dump-config", "--rows-dir"])
            .arg(&rows)
            .args([
                "--extract-metadata-xml",
                "--extract-module-text",
                "--no-binary-rows",
                "--platform",
                "8.3.27",
                "-o",
            ])
            .arg(&db)
            .args(flags)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        for tree in [&cf, &db] {
            assert!(tree.join("Configuration.xml").is_file());
            let info = fs::read_to_string(tree.join("ConfigDumpInfo.xml")).unwrap();
            assert!(info.contains(CONFIG) && !info.contains(OPAQUE), "{info}");
        }
    }

    // Same stored versions, different inventory. Reusing the old tree
    // would also reuse any absence proofs made before the nil entry.
    let base = temp.0.join("base.cf");
    let mut entries = canonical_configuration_entries("OfflineDemo");
    entries.push(packed(
        "versions",
        &format!(r#"{{1,2,"",{FIRST_VERSION},"{CONFIG}",{FIRST_VERSION}}}"#),
    ));
    fs::write(
        &base,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
    let tree = temp.0.join("indexed");
    indexed(&base, &tree, "2.20");
    let report = success(run(&input, &tree, "2.20", &["--update"]));
    assert_eq!(report["update"]["mode"], "full", "{report}");
}

#[test]
fn missing_listed_body_preserves_the_tree_and_index_on_overwrite_and_update() {
    let temp = TempDirectory::new();
    let base = temp.0.join("base.cf");
    fs::write(
        &base,
        versioned_archive("OfflineDemo", 1, FIRST_VERSION, FIRST_VERSION),
    )
    .unwrap();
    let input = temp.0.join("incomplete.cf");
    let entries = versioned_entries("OfflineDemo", 2, FIRST_VERSION, NEXT_VERSION);
    fs::write(
        &input,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
    for flag in ["--overwrite", "--update"] {
        let tree = temp.0.join(flag);
        legacy_indexed(&base, &tree, "2.21", true);
        let before = common::files(&tree);
        let output = run(&input, &tree, "2.21", &[flag]);
        assert!(!output.status.success(), "{flag}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(SECOND_OPAQUE), "{flag} {error}");
        assert_eq!(common::files(&tree), before, "{flag}");
    }
}

#[test]
fn resaved_incremental_and_full_updates_all_check_the_complete_current_image() {
    let temp = TempDirectory::new();
    let base = temp.0.join("base.cf");
    fs::write(
        &base,
        versioned_archive("OfflineDemo", 1, FIRST_VERSION, FIRST_VERSION),
    )
    .unwrap();
    for (scenario, name, config_version, body_version) in [
        ("resaved", "OfflineDemo", FIRST_VERSION, FIRST_VERSION),
        ("incremental", "OfflineDemo", FIRST_VERSION, NEXT_VERSION),
        ("full", "NewName", NEXT_VERSION, FIRST_VERSION),
    ] {
        let input = temp.0.join(format!("{scenario}.cf"));
        fs::write(
            &input,
            versioned_archive(name, 2, config_version, body_version),
        )
        .unwrap();
        assert_ne!(fs::read(&base).unwrap(), fs::read(&input).unwrap());
        let tree = temp.0.join(format!("{scenario}-strict"));
        legacy_indexed(&base, &tree, "2.21", true);
        let before = common::files(&tree);
        let output = run(&input, &tree, "2.21", &["--update"]);
        assert_eq!(output.status.code(), Some(2));
        let default: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(default["update"]["mode"], "full");
        assert_eq!(default["errors"][0]["code"], "update_failed");
        assert!(
            default["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains("ConfigDumpInfo.xml")
        );
        assert_eq!(common::files(&tree), before);
        let strict = refused(
            run(&input, &tree, "2.21", &["--update", "--fail-on-opaque"]),
            OPAQUE,
        );
        assert_eq!(strict["update"]["mode"], "full");
        assert_eq!(strict["export"]["storage"]["physical_entries"], 6);
        assert_eq!(strict["export"]["storage"]["failed"], 1);
        assert!(
            strict["export"]["storage"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["logical_name"] == SECOND_OPAQUE
                    && entry["disposition"] == "opaque")
        );
        assert_eq!(
            common::files(&tree),
            before,
            "{scenario}: original files/index changed"
        );
    }
}

#[test]
fn strict_successful_update_replaces_metadata_and_moves_the_index() {
    let temp = TempDirectory::new();
    let base = temp.0.join("base.cf");
    let input = temp.0.join("new.cf");
    let tree = temp.0.join("tree");
    fs::write(&base, archive("OfflineDemo", false)).unwrap();
    fs::write(&input, archive("NewName", false)).unwrap();
    indexed(&base, &tree, "2.21");
    let old_index = fs::read(tree.join(".ibcmd/index.tsv")).unwrap();
    let keep = tree.join(format!(".ibcmd-export-{CONFIG}/personal/empty"));
    fs::create_dir_all(&keep).unwrap();
    let report = success(run(
        &input,
        &tree,
        "2.21",
        &["--update", "--fail-on-opaque"],
    ));
    assert_eq!(report["update"]["mode"], "full");
    assert_eq!(report["export"]["storage"]["opaque"], 0);
    assert!(
        fs::read_to_string(tree.join("Configuration.xml"))
            .unwrap()
            .contains("<Name>NewName</Name>")
    );
    assert_ne!(fs::read(tree.join(".ibcmd/index.tsv")).unwrap(), old_index);
    assert!(keep.is_dir());
    assert_eq!(
        fs::read_to_string(tree.join(".user/notes.txt")).unwrap(),
        "retained unindexed user file"
    );
    assert_eq!(
        fs::read_to_string(tree.join(".git/config")).unwrap(),
        "retained user repository metadata"
    );
    let again = success(run(&input, &tree, "2.21", &["--update"]));
    assert_eq!(again["update"]["mode"], "unchanged");
    assert!(again["export"].is_null());
}

#[test]
fn a_missing_indexed_file_cannot_be_unchanged_even_without_a_marker() {
    let temp = TempDirectory::new();
    let input = temp.0.join("base.cf");
    let tree = temp.0.join("out");
    fs::write(&input, archive("Example", false)).unwrap();
    indexed(&input, &tree, "2.20");
    fs::rename(tree.join("Configuration.xml"), temp.0.join("aside")).unwrap();
    let output = run(&input, &tree, "2.20", &["--update"]);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("Configuration.xml"), "{error}");
    assert!(
        error.contains("empty directory") && !error.contains("--overwrite"),
        "{error}"
    );
    assert!(!tree.join("Configuration.xml").exists());
}

#[test]
fn unowned_export_leftovers_warn_without_blocking_a_healthy_tree() {
    let temp = TempDirectory::new();
    let input = temp.0.join("base.cf");
    fs::write(&input, archive("Example", false)).unwrap();
    for first in ["--index", "--update"] {
        let tree = temp.0.join(first);
        let empty = tree.join(format!(".ibcmd-export-{CONFIG}"));
        let unlocked = tree.join(format!(".ibcmd-export-{FIRST_VERSION}"));
        fs::create_dir_all(&empty).unwrap();
        fs::create_dir(&unlocked).unwrap();
        fs::write(unlocked.join("lock"), "").unwrap();
        for flags in [
            &[first][..],
            &["--update"][..],
            &["--overwrite", "--index"][..],
        ] {
            let output = run(&input, &tree, "2.20", flags);
            let warnings = String::from_utf8_lossy(&output.stderr);
            assert!(
                warnings.contains("warning") && warnings.contains(CONFIG),
                "{warnings}"
            );
            assert!(warnings.contains(FIRST_VERSION), "{warnings}");
            success(output);
            assert!(tree.join("Configuration.xml").is_file());
            assert!(tree.join(".ibcmd/index.tsv").is_file());
            assert!(empty.is_dir() && unlocked.join("lock").is_file());
        }
        let output = run(&input, &tree, "2.20", &[]);
        assert!(!output.status.success());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("--overwrite"));
    }
}

#[test]
fn overwrite_warns_and_preserves_an_unverified_export_temporary_file() {
    let temp = TempDirectory::new();
    let input = temp.0.join("base.cf");
    let tree = temp.0.join("out");
    fs::write(&input, archive("Example", false)).unwrap();
    fs::create_dir(&tree).unwrap();
    let name = format!(".ibcmd-export-{CONFIG}.tmp");
    let leftover = tree.join(&name);
    fs::write(&leftover, b"unknown owner").unwrap();
    assert!(!run(&input, &tree, "2.20", &[]).status.success());

    for _ in 0..2 {
        fs::write(tree.join("stale"), b"old").unwrap();
        let output = run(&input, &tree, "2.20", &["--overwrite"]);
        let warning = String::from_utf8_lossy(&output.stderr);
        assert!(
            warning.contains("warning") && warning.contains(&name),
            "{warning}"
        );
        success(output);
        assert_eq!(fs::read(&leftover).unwrap(), b"unknown owner");
        assert!(tree.join("Configuration.xml").is_file());
        assert!(!tree.join("stale").exists());
    }
}

#[test]
fn overwrite_still_refuses_unexpected_entries_with_the_export_prefix() {
    let temp = TempDirectory::new();
    let input = temp.0.join("base.cf");
    fs::write(&input, archive("Example", false)).unwrap();
    for directory in [false, true] {
        let tree = temp.0.join(format!("out-{directory}"));
        fs::create_dir(&tree).unwrap();
        if directory {
            let path = tree.join(format!(".ibcmd-export-{CONFIG}.tmp"));
            fs::create_dir(&path).unwrap();
            fs::write(path.join("personal"), b"keep").unwrap();
        } else {
            fs::write(tree.join(".ibcmd-export-personal.tmp"), b"keep").unwrap();
        }
        let before = common::files(&tree);
        let output = run(&input, &tree, "2.20", &["--overwrite"]);
        assert!(!output.status.success());
        assert_eq!(common::files(&tree), before);
    }
}

#[test]
fn interrupted_overwrite_blocks_the_same_input_fast_path_and_preserves_recovery_data() {
    let temp = TempDirectory::new();
    let input = temp.0.join("base.cf");
    let tree = temp.0.join("out");
    fs::write(&input, archive("Example", false)).unwrap();
    indexed(&input, &tree, "2.20");
    let scratch = ".ibcmd-export-aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
    let old = tree.join(scratch).join("old");
    fs::create_dir_all(&old).unwrap();
    fs::write(tree.join(".ibcmd-overwrite-pending"), scratch).unwrap();
    fs::rename(
        tree.join("Configuration.xml"),
        old.join("Configuration.xml"),
    )
    .unwrap();
    let before = common::files(&tree);
    for flag in ["--update", "--overwrite"] {
        let output = run(&input, &tree, "2.20", &[flag]);
        assert!(!output.status.success(), "{flag}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains(".ibcmd-overwrite-pending"), "{error}");
        assert_eq!(common::files(&tree), before);
    }
    for command in ["load", "bootstrap"] {
        let destination = temp.0.join(format!("{command}.cf"));
        let mut reader = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"));
        reader.args(["cf", command]).arg(&tree).arg(&destination);
        if command == "load" {
            reader.arg("--base").arg(&input);
        }
        let result = reader.output().unwrap();
        assert!(!result.status.success());
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(error.contains(".ibcmd-overwrite-pending"), "{error}");
        assert!(!destination.exists());
    }
}

#[test]
fn overwrite_replaces_the_contents_of_the_current_directory() {
    let temp = TempDirectory::new();
    let input = temp.0.join("input.cf");
    fs::write(&input, archive("OfflineDemo", false)).unwrap();
    let tree = temp.0.join("out");
    fs::create_dir(&tree).unwrap();
    fs::write(tree.join("stale"), "old").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .current_dir(&tree)
        .args(["cf", "export"])
        .arg(input.canonicalize().unwrap())
        .args([".", "--overwrite"])
        .env("PATH", "")
        .output()
        .unwrap();
    success(output);
    assert!(tree.join("Configuration.xml").is_file());
    assert!(!tree.join("stale").exists());
}

#[cfg(any(unix, windows))]
#[test]
fn overwrite_keeps_the_directory_link_and_replaces_its_contents() {
    let temp = TempDirectory::new();
    let input = temp.0.join("input.cf");
    fs::write(&input, archive("OfflineDemo", false)).unwrap();
    let tree = temp.0.join("out");
    fs::create_dir(&tree).unwrap();
    fs::write(tree.join("stale"), "old").unwrap();
    let link = temp.0.join("link");
    #[cfg(unix)]
    std::os::unix::fs::symlink("out", &link).unwrap();
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_dir("out", &link) {
        if error.raw_os_error() == Some(1314) {
            return; // ERROR_PRIVILEGE_NOT_HELD
        }
        panic!("failed to create directory link: {error}");
    }

    success(run(&input, &link, "2.20", &["--overwrite"]));
    assert!(link.is_symlink());
    assert!(tree.join("Configuration.xml").is_file());
    assert!(!tree.join("stale").exists());
}

fn assert_root_recovery(output: &Output, code: &str, cause: &str) {
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    let error = &report["errors"][0];
    assert_eq!(error["code"], code, "{report}");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains(cause), "{message}");
    assert!(message.contains("previous export was kept"), "{message}");
    assert!(message.contains("partial result"), "{message}");
    assert!(message.contains("empty directory"), "{message}");
}

#[test]
fn missing_extension_root_preserves_the_tree_and_explains_recovery() {
    let temp = common::Scratch::new("missing-extension-root");
    let source = fs::read(common::fixture("test_extension/input.cfe")).unwrap();
    let archive = ibcmd_cf::archive::decode_packed_archive(
        std::io::Cursor::new(&source),
        ResourceLimits::for_input_bytes(source.len() as u64),
        ibcmd_core::artifact::StorageProfileId::parse("storage:cf-cli").unwrap(),
    )
    .unwrap();
    let manifest = archive
        .entries()
        .iter()
        .find(|entry| entry.name() == "configinfo")
        .unwrap();
    let entries = vec![Format15Element::named(
        "configinfo",
        Some(manifest.payload().to_vec()),
    )];
    let input = temp.join("missing.cfe");
    fs::write(
        &input,
        write_format15_to_vec(&Format15Document::new(7, entries)).unwrap(),
    )
    .unwrap();
    let tree = temp.join("tree");
    let empty = common::export(&input, &tree);
    assert_eq!(empty.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&empty.stderr).contains("previous export was kept"));
    fs::write(tree.join("Configuration.xml"), b"previous").unwrap();
    let before = common::files(&tree);
    let output = common::export(&input, &tree);
    assert_eq!(output.status.code(), Some(2));
    assert_root_recovery(&output, "export_failed", "configuration root");
    assert_eq!(common::files(&tree), before);
}

#[test]
fn missing_root_reports_the_decoder_error_even_after_other_opaque_entries() {
    use ibcmd_rs::metadata_model::brace::{Brace, parse_row, serialize_row};

    let temp = TempDirectory::new();
    let input = temp.0.join("refused-root.cf");
    let tree = temp.0.join("out");
    let mut elements = configuration_entries_with("OfflineDemo", |plain| {
        let mut row = parse_row(&plain).unwrap();
        let fields = row.as_list_mut().unwrap()[3].as_list_mut().unwrap()[1]
            .as_list_mut()
            .unwrap()[1]
            .as_list_mut()
            .unwrap();
        fields[40].as_list_mut().unwrap()[0] = Brace::num(0);
        serialize_row(&row)
    });
    elements.insert(2, packed(OPAQUE, "unrelated body"));
    let bytes = write_format15_to_vec(&Format15Document::new(7, elements)).unwrap();
    fs::write(&input, bytes).unwrap();

    let output = run(&input, &tree, "2.20", &["--index"]);
    assert_eq!(output.status.code(), Some(2));
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    let error = &report["errors"][0];
    assert_eq!(error["code"], "missing_root_descriptor");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("Configuration.xml"), "{message}");
    assert!(message.contains("field 40"), "{message}");
    assert!(!tree.join(".ibcmd/index.tsv").exists());

    let base = temp.0.join("base.cf");
    fs::write(&base, archive("Example", false)).unwrap();
    let existing = temp.0.join("existing");
    indexed(&base, &existing, "2.20");
    let before = common::files(&existing);
    let output = run(&input, &existing, "2.20", &["--overwrite", "--index"]);
    assert_eq!(output.status.code(), Some(2));
    assert_root_recovery(&output, "missing_root_descriptor", "field 40");
    assert_eq!(common::files(&existing), before);
    success(run(&base, &existing, "2.20", &["--overwrite", "--index"]));
    assert!(existing.join(".ibcmd/index.tsv").is_file());
    assert!(!existing.join(".user").exists());
    let again = success(run(&base, &existing, "2.20", &["--update"]));
    assert_eq!(again["update"]["mode"], "unchanged");

    let converted = temp.0.join("converted");
    let output = Command::new(env!("CARGO_BIN_EXE_ibcmd-rs"))
        .arg("convert")
        .arg(&input)
        .arg(&converted)
        .args([
            "--source-format",
            "cf",
            "--target-format",
            "xml",
            "--source-profile",
            "platform-8.3.27.1989",
            "--target-profile",
            "xml-2.20",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stderr).unwrap();
    let error = &report["errors"][0];
    assert_eq!(error["path"], "Configuration.xml", "{report}");
    assert!(error["message"].as_str().unwrap().contains("field 40"));
    assert!(!converted.exists());
}

#[test]
fn export_without_fail_on_opaque_still_fails_when_configuration_xml_is_missing() {
    let temp = TempDirectory::new();
    let input = temp.0.join("opaque-root.cf");
    let tree = temp.0.join("out");
    let mut elements = canonical_configuration_entries("OfflineDemo");
    elements.pop(); // drop the decodable Configuration root body
    elements.push(packed(CONFIG, "{999,\"unrecognized-root-record\"}"));
    let bytes = write_format15_to_vec(&Format15Document::new(7, elements)).unwrap();
    fs::write(&input, bytes).unwrap();

    for extra in [&[][..], &["--index"][..]] {
        let dir = if extra.is_empty() {
            tree.clone()
        } else {
            temp.0.join("out-indexed")
        };
        let output = run(&input, &dir, "2.20", extra);
        assert!(
            !output.status.success(),
            "missing Configuration.xml must never succeed: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let report: Value = serde_json::from_slice(&output.stderr).unwrap();
        assert_eq!(report["ok"], false);
        assert!(
            report["errors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|error| error["code"] == "missing_root_descriptor"),
            "{report}"
        );
        assert!(!dir.join("Configuration.xml").exists());
        assert!(!dir.join(".ibcmd/index.tsv").exists());
    }
}
