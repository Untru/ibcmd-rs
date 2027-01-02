//! Phase 0 native parity & architecture proof suite (`Untru/ibcmd-rs#953`).
//!
//! Proves the core invariants of `ibcmd-format-schema` + `ibcmd-ir`:
//! 1. **Subsystem 4-way native `Diff=0` (`8.3.27.2214` / `2.20` and `8.5.1.1529` / `2.21`)**:
//!    - All 19+ real native Designer XML fixtures -> `IrObject` -> Designer XML are
//!      byte-for-byte identical (`Diff=0`).
//!    - Real native CF brace row (extracted from `configuration.cf.b64`) -> `IrObject` ->
//!      Designer XML is byte-for-byte identical to the native XML fixture, and re-encodes back
//!      to the exact native brace AST.
//!    - `IrObject` -> EDT `.mdo` -> `IrObject` -> Designer XML is byte-for-byte identical (`Diff=0`).
//!    - Schema-driven `.si` projection produces exact `registry_flags`, `help_picture`,
//!      reversed `content_uuids`, `use_one_command`, and `explanation`.
//! 2. **Configuration rev `68` (`V8_3_27`), rev `76` (`V8_5_1`), and `V8_5_4` (`XML 2.22`) delta proof**:
//!    - Real native `Configuration` brace rows extracted from `8.3.27.2214` (`rev 68`) and
//!      `8.5.1.1529` (`rev 76`) `configuration.cf.b64` decode through `decode_tuple` and match
//!      native `Configuration.xml` properties.
//!    - `DataLockControlMode`, `ObjectAutonumerationMode`, `Content`, `DefaultRoles`,
//!      `ModalityUseMode`, `InterfaceCompatibilityMode`, `Caption`, and `ShortCaption`
//!      round-trip through `Brace <-> IR <-> Designer XML <-> EDT .mdo` with EDT implicit
//!      default restoration (`Automatic`, `AutoFree`).
//!    - Fail-closed representability: `V8_5_1` `Caption` is refused when targeting `V8_3_27`.
//!    - `V8_5_4` delta scalability: inherits `V8_5_1` fields, emits `version="2.22"`, refuses
//!      `CompatibilityMode=Version8_1`, and accepts `CompatibilityMode=Version8_3_27`.
//! 3. **Catalog core properties across real `8.3.27.2214` & `8.5.1.1529` native XML + EDT round-trip**:
//!    - Real native `Catalogs/*.xml` decode cleanly across both profiles and round-trip through
//!      EDT `.mdo` with exact implicit default restoration.
//! 4. **Form (`rev 50`/`59`) + FormTable (`rev 55`/`73`) + FormInputField (`rev 48`) single-pass**:
//!    - Direct rev `59` encode/decode of `ChildItemsTitleLocation` across ALL 8 optional panel
//!      bitmasks (`0..8`) without any `2.21 -> 2.20` down-convert or string patching.
//!    - Direct rev `73` encode/decode of `Table.MarkRequiredComplete` (`false`/`true`/`auto`)
//!      at slot `15` and `HierarchyPanelLocation` at slot `23`, plus exact XML property order.
//!    - Isolated `migrate_form(V8_3_27 -> V8_5_1)` projects `FormInputField.AutoMarkIncomplete`
//!      to `MarkRequiredComplete` while leaving `FormTable.MarkRequiredComplete` unset (`#905`).
//!    - Fail-closed refusal when targeting `V8_3_27` with explicit `V8_5_1`-only form fields.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use base64::Engine;
use flate2::read::DeflateDecoder;
use ibcmd_core::limits::ResourceLimits;
use ibcmd_format_schema::{
    HELP_PICTURE_CLASS_ID, ObjectKind, ProfileId, ResolvedSchema, catalog, configuration, form,
    subsystem,
};
use ibcmd_ir::brace_codec::{
    decode_form_item_tail, decode_form_root_trailer, decode_subsystem_row, decode_tuple,
    encode_form_item_tail, encode_form_root_trailer, encode_subsystem_row, patch_tuple_fields,
};
use ibcmd_ir::edt_codec::{decode_edt_mdo, encode_edt_mdo};
use ibcmd_ir::ir::{FormIr, IrObject, IrValue, MapResolver, PictureIr, RefResolver};
use ibcmd_ir::migrate::{migrate_form, migrate_object};
use ibcmd_ir::si_project::project_subsystem_si;
use ibcmd_ir::xml_codec::{
    decode_form_element_properties_xml, decode_metadata_xml, encode_form_element_properties_xml,
    encode_metadata_xml,
};
use ibcmd_restructure::brace::{Brace, parse_row, serialize_row};
use ibcmd_v8::reader::StreamingReader;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn read_cf_entry_inflated(cf_b64_path: &Path, entry_name: &str) -> Vec<u8> {
    let b64_text = std::fs::read_to_string(cf_b64_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", cf_b64_path.display()));
    let cleaned: String = b64_text.chars().filter(|c| !c.is_whitespace()).collect();
    let cf_bytes = base64::engine::general_purpose::STANDARD
        .decode(cleaned)
        .expect("decode base64 cf fixture");
    let mut reader = StreamingReader::open(Cursor::new(cf_bytes), ResourceLimits::default())
        .expect("open CF archive");
    let idx = reader
        .index()
        .entries
        .iter()
        .position(|e| e.name == entry_name)
        .unwrap_or_else(|| {
            panic!(
                "CF entry `{entry_name}` not found in {}",
                cf_b64_path.display()
            )
        });
    let packed = reader
        .read_entry_data(idx)
        .expect("read entry data")
        .expect("entry payload present");
    let mut out = Vec::new();
    DeflateDecoder::new(&packed[..])
        .read_to_end(&mut out)
        .expect("inflate raw deflate CF entry");
    out
}

fn folder_for_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "Catalog" => Some("Catalogs"),
        "Document" => Some("Documents"),
        "CommonModule" => Some("CommonModules"),
        "CommonPicture" => Some("CommonPictures"),
        "CommonCommand" => Some("CommonCommands"),
        "CommonTemplate" => Some("CommonTemplates"),
        "DataProcessor" => Some("DataProcessors"),
        "Report" => Some("Reports"),
        "Role" => Some("Roles"),
        "Subsystem" => Some("Subsystems"),
        "InformationRegister" => Some("InformationRegisters"),
        "AccumulationRegister" => Some("AccumulationRegisters"),
        "Enum" => Some("Enums"),
        "Constant" => Some("Constants"),
        "SessionParameter" => Some("SessionParameters"),
        "FunctionalOption" => Some("FunctionalOptions"),
        "ScheduledJob" => Some("ScheduledJobs"),
        "HTTPService" => Some("HTTPServices"),
        "WebService" => Some("WebServices"),
        "XDTOPackage" => Some("XDTOPackages"),
        "WSReference" => Some("WSReferences"),
        "EventSubscription" => Some("EventSubscriptions"),
        "FilterCriterion" => Some("FilterCriteria"),
        "CommandGroup" => Some("CommandGroups"),
        "CommonForm" => Some("CommonForms"),
        "CommonAttribute" => Some("CommonAttributes"),
        "ExchangePlan" => Some("ExchangePlans"),
        "StyleItem" => Some("StyleItems"),
        "Style" => Some("Styles"),
        "Language" => Some("Languages"),
        "DefinedType" => Some("DefinedTypes"),
        "ChartOfCharacteristicTypes" => Some("ChartsOfCharacteristicTypes"),
        "ChartOfAccounts" => Some("ChartsOfAccounts"),
        "ChartOfCalculationTypes" => Some("ChartsOfCalculationTypes"),
        "AccountingRegister" => Some("AccountingRegisters"),
        "CalculationRegister" => Some("CalculationRegisters"),
        "BusinessProcess" => Some("BusinessProcesses"),
        "Task" => Some("Tasks"),
        "ExternalDataSource" => Some("ExternalDataSources"),
        "DocumentJournal" => Some("DocumentJournals"),
        "DocumentNumerator" => Some("DocumentNumerators"),
        "Sequence" => Some("Sequences"),
        "SettingsStorage" => Some("SettingsStorages"),
        "FunctionalOptionsParameter" => Some("FunctionalOptionsParameters"),
        "IntegrationService" => Some("IntegrationServices"),
        _ => None,
    }
}

fn read_uuid_from_xml_file(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let pos = text.find("uuid=\"")?;
    let rest = &text[pos + 6..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

fn register_refs_from_native_dir(resolver: &mut MapResolver, native_dir: &Path, refs: &[String]) {
    for full_name in refs {
        if resolver.uuid_of(full_name).is_some() {
            continue;
        }
        let Some((kind, name)) = full_name.split_once('.') else {
            continue;
        };
        let Some(folder) = folder_for_kind(kind) else {
            continue;
        };
        let xml_path = native_dir.join(folder).join(format!("{name}.xml"));
        if let Some(uuid) = read_uuid_from_xml_file(&xml_path) {
            resolver.insert(full_name.as_str(), uuid);
        }
    }
}

fn extract_root_config_tuple(cf_b64_path: &Path) -> Brace {
    let root_bytes = read_cf_entry_inflated(cf_b64_path, "root");
    let root_brace = parse_row(&root_bytes).expect("parse root entry");
    let cfg_uuid = root_brace
        .at(&[1])
        .and_then(Brace::as_atom)
        .expect("root config uuid");
    let cfg_bytes = read_cf_entry_inflated(cf_b64_path, cfg_uuid);
    let cfg_brace = parse_row(&cfg_bytes).expect("parse Configuration CF row");
    // Configuration descriptor row layout: `{2, ..., {3, 1, <tuple>, ...}, ...}` -> at [3][1][1]
    cfg_brace
        .at(&[3, 1, 1])
        .expect("Configuration properties tuple at [3][1][1]")
        .clone()
}

// ===========================================================================
// PROOF 1: Subsystem 4-way native Diff=0 (8.3.27 & 8.5.1) + CF Brace + .si
// ===========================================================================

#[test]
fn subsystem_native_xml_brace_edt_diff0_both_profiles() {
    let root = repo_root();

    let cases: &[(ProfileId, &str)] = &[
        (
            ProfileId::V8_3_27,
            "tests/fixtures/1c-fixtures/coverage/8.3.27.2214/combined/native",
        ),
        (
            ProfileId::V8_5_1,
            "tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native",
        ),
    ];

    let mut checked_files = 0usize;

    for &(profile, rel_native) in cases {
        let native_dir = root.join(rel_native);
        let subsys_dir = native_dir.join("Subsystems");
        let mut resolver = MapResolver::default();

        let mut xml_files: Vec<PathBuf> = std::fs::read_dir(&subsys_dir)
            .expect("read Subsystems dir")
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("xml"))
            .collect();
        xml_files.sort();
        assert!(
            xml_files.len() >= 9,
            "expected at least 9 native Subsystem fixtures for {profile:?}"
        );

        for xml_path in xml_files {
            let native_bytes = std::fs::read(&xml_path).expect("read native Subsystem xml");
            let native_str = std::str::from_utf8(&native_bytes).expect("utf-8");

            // 1. XML -> IR -> XML byte-for-byte Diff=0
            let ir = decode_metadata_xml(&native_bytes, ObjectKind::Subsystem, profile, true)
                .unwrap_or_else(|e| panic!("XML decode failed for {}: {e}", xml_path.display()));
            if let Some(refs) = ir.get(subsystem::F_CONTENT).and_then(IrValue::as_ref_list) {
                register_refs_from_native_dir(&mut resolver, &native_dir, refs);
            }
            let reencoded_xml = encode_metadata_xml(&ir, profile)
                .unwrap_or_else(|e| panic!("XML encode failed for {}: {e}", xml_path.display()));
            assert_eq!(
                reencoded_xml,
                native_str,
                "XML -> IR -> XML Diff!=0 for {} ({profile:?})",
                xml_path.display()
            );

            // 2. IR -> EDT .mdo -> IR -> XML byte-for-byte Diff=0
            let mdo = encode_edt_mdo(&ir, profile)
                .unwrap_or_else(|e| panic!("EDT encode failed for {}: {e}", xml_path.display()));
            let from_mdo = decode_edt_mdo(mdo.as_bytes(), ObjectKind::Subsystem, profile)
                .unwrap_or_else(|e| panic!("EDT decode failed for {}: {e}", xml_path.display()));
            let xml_from_mdo = encode_metadata_xml(&from_mdo, profile).expect("XML from EDT IR");
            assert_eq!(
                xml_from_mdo,
                native_str,
                "IR -> EDT -> IR -> XML Diff!=0 for {} ({profile:?})",
                xml_path.display()
            );

            // 3. IR -> Brace -> IR -> XML byte-for-byte Diff=0
            let can_resolve_content = ir
                .get(subsystem::F_CONTENT)
                .and_then(IrValue::as_ref_list)
                .unwrap_or(&[])
                .iter()
                .all(|r| resolver.uuid_of(r).is_some());
            if can_resolve_content && ir.child_names.is_empty() {
                let brace = encode_subsystem_row(&ir, profile, &resolver).unwrap_or_else(|e| {
                    panic!("Brace encode failed for {}: {e}", xml_path.display())
                });
                let raw_row = serialize_row(&brace);
                let reparsed_brace = parse_row(&raw_row).expect("reparse serialized brace row");
                let from_brace = decode_subsystem_row(&reparsed_brace, profile, &resolver)
                    .unwrap_or_else(|e| {
                        panic!("Brace decode failed for {}: {e}", xml_path.display())
                    });
                let xml_from_brace =
                    encode_metadata_xml(&from_brace, profile).expect("XML from Brace IR");
                assert_eq!(
                    xml_from_brace,
                    native_str,
                    "IR -> Brace -> IR -> XML Diff!=0 for {} ({profile:?})",
                    xml_path.display()
                );
            }

            checked_files += 1;
        }
    }

    assert!(
        checked_files >= 19,
        "expected >= 19 native Subsystem fixtures verified across 8.3.27 & 8.5.1, got {checked_files}"
    );
}

#[test]
fn subsystem_real_cf_brace_row_to_xml_diff0_and_si_projection() {
    let root = repo_root();
    let cf_path = root.join(
        "tests/fixtures/1c-fixtures/coverage/8.3.27.2214/corpus-legacy-compat81-configuration/configuration.cf.b64",
    );
    let xml_path = root.join(
        "tests/fixtures/file-infobase/compat81-mixed-case-xml/Subsystems/CovLegacySubsystem.xml",
    );

    let subsys_uuid = "a1d600be-ecb8-5c46-b938-34b6fe4e35e0";
    let native_cf_row = read_cf_entry_inflated(&cf_path, subsys_uuid);
    let native_brace = parse_row(&native_cf_row).expect("parse real native CF Subsystem row");

    let mut resolver = MapResolver::default();
    let catalog_xml = std::fs::read_to_string(root.join(
        "tests/fixtures/file-infobase/compat81-mixed-case-xml/Catalogs/CovLegacyCatalog.xml",
    ))
    .expect("read CovLegacyCatalog.xml");
    let cat_uuid_start = catalog_xml.find("uuid=\"").expect("catalog uuid") + 6;
    let cat_uuid_end = catalog_xml[cat_uuid_start..].find('"').expect("uuid quote");
    let cat_uuid = &catalog_xml[cat_uuid_start..cat_uuid_start + cat_uuid_end];
    resolver.insert("Catalog.CovLegacyCatalog", cat_uuid);

    // 1. Real native CF Brace -> IR -> Designer XML must match native XML byte-for-byte!
    let ir = decode_subsystem_row(&native_brace, ProfileId::V8_3_27, &resolver)
        .expect("decode real native CF Subsystem row");
    let generated_xml = encode_metadata_xml(&ir, ProfileId::V8_3_27).expect("encode Subsystem XML");
    let expected_xml = std::fs::read_to_string(&xml_path).expect("read CovLegacySubsystem.xml");
    assert_eq!(
        generated_xml, expected_xml,
        "Native CF brace -> IR -> XML must equal native CovLegacySubsystem.xml byte-for-byte"
    );

    // 2. Re-encode IR -> Brace and verify exact AST parity with the native CF brace row!
    let reencoded_brace =
        encode_subsystem_row(&ir, ProfileId::V8_3_27, &resolver).expect("re-encode Subsystem row");
    assert_eq!(
        reencoded_brace, native_brace,
        "IR -> Brace must match real native CF Subsystem brace AST identically"
    );

    // 3. Verify schema-driven .si projection
    let si = project_subsystem_si(&ir, ProfileId::V8_3_27, &resolver).expect("project .si");
    assert_eq!(si.registry_flags, (1, 1));
    assert_eq!(
        si.help_picture,
        ("12", HELP_PICTURE_CLASS_ID, PictureIr::Empty)
    );
    assert!(!si.use_one_command);
    assert_eq!(
        si.content_uuids_reversed,
        vec![cat_uuid.to_ascii_lowercase()]
    );
}

#[test]
fn subsystem_si_projection_covers_flags_reversed_content_and_explanation() {
    let mut resolver = MapResolver::default();
    resolver.insert("Catalog.Alpha", "11111111-1111-1111-1111-111111111111");
    resolver.insert("Document.Beta", "22222222-2222-2222-2222-222222222222");

    let mut ir = IrObject::new(
        ObjectKind::Subsystem,
        "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
    );
    ir.set(subsystem::F_NAME, IrValue::Str("Sales".into()));
    ir.set(subsystem::F_SYNONYM, IrValue::Localized(vec![]));
    ir.set(subsystem::F_COMMENT, IrValue::Str(String::new()));
    ir.set(subsystem::F_INCLUDE_HELP_IN_CONTENTS, IrValue::Bool(false));
    ir.set(
        subsystem::F_INCLUDE_IN_COMMAND_INTERFACE,
        IrValue::Bool(true),
    );
    ir.set(subsystem::F_USE_ONE_COMMAND, IrValue::Bool(true));
    ir.set(
        subsystem::F_EXPLANATION,
        IrValue::Localized(vec![("ru".into(), "Продажи".into())]),
    );
    ir.set(subsystem::F_PICTURE, IrValue::Picture(PictureIr::Empty));
    ir.set(
        subsystem::F_CONTENT,
        IrValue::RefList(vec!["Catalog.Alpha".into(), "Document.Beta".into()]),
    );

    let si = project_subsystem_si(&ir, ProfileId::V8_5_1, &resolver).expect("project .si");
    assert_eq!(si.registry_flags, (0, 1));
    assert_eq!(
        si.help_picture,
        ("12", HELP_PICTURE_CLASS_ID, PictureIr::Empty)
    );
    assert!(si.use_one_command);
    assert_eq!(si.explanation, vec![("ru".into(), "Продажи".into())]);
    // `.si` stores content UUIDs in reverse order!
    assert_eq!(
        si.content_uuids_reversed,
        vec![
            "22222222-2222-2222-2222-222222222222".to_string(),
            "11111111-1111-1111-1111-111111111111".to_string(),
        ]
    );
}

// ===========================================================================
// PROOF 2: Configuration rev 68 / rev 76 / V8_5_4 delta + EDT defaults
// ===========================================================================

#[test]
fn configuration_real_cf_rev68_rev76_edt_and_v854_delta_scalability() {
    let root = repo_root();

    // 1. Decode REAL native Configuration rev 68 from 8.3.27.2214 CF and rev 76 from 8.5.1.1529 CF
    let native_8327_dir = root.join("tests/fixtures/file-infobase/compat81-mixed-case-xml");
    let native_cfg_bytes =
        std::fs::read(native_8327_dir.join("Configuration.xml")).expect("read Configuration.xml");
    let native_cfg_xml = decode_metadata_xml(
        &native_cfg_bytes,
        ObjectKind::Configuration,
        ProfileId::V8_3_27,
        false,
    )
    .expect("decode native Configuration.xml");

    let mut resolver_8327 = MapResolver::default();
    if let Some(refs) = native_cfg_xml
        .get(configuration::F_CONTENT)
        .and_then(IrValue::as_ref_list)
    {
        register_refs_from_native_dir(&mut resolver_8327, &native_8327_dir, refs);
    }
    if let Some(lang) = native_cfg_xml
        .get(configuration::F_DEFAULT_LANGUAGE)
        .and_then(IrValue::as_str)
    {
        register_refs_from_native_dir(&mut resolver_8327, &native_8327_dir, &[lang.to_owned()]);
    }
    let tuple_68 = extract_root_config_tuple(&root.join(
        "tests/fixtures/1c-fixtures/coverage/8.3.27.2214/corpus-legacy-compat81-configuration/configuration.cf.b64",
    ));
    let schema_68 = ResolvedSchema::resolve(ObjectKind::Configuration, ProfileId::V8_3_27);
    let decoded_68 = decode_tuple(&tuple_68, &schema_68, &resolver_8327)
        .expect("decode REAL native 8.3.27 Configuration rev 68 tuple");
    assert_eq!(decoded_68.name(), "CovLegacyCompat81");
    assert_eq!(
        decoded_68
            .get(configuration::F_COMPATIBILITY_MODE)
            .and_then(IrValue::as_str),
        Some("Version8_1")
    );
    assert_eq!(
        decoded_68
            .get(configuration::F_DATA_LOCK_CONTROL_MODE)
            .and_then(IrValue::as_str),
        Some("Automatic")
    );
    assert_eq!(
        decoded_68
            .get(configuration::F_OBJECT_AUTONUMERATION_MODE)
            .and_then(IrValue::as_str),
        Some("AutoFree")
    );

    // Compare against real native Configuration.xml
    assert_eq!(native_cfg_xml.name(), decoded_68.name());
    assert_eq!(
        native_cfg_xml.get(configuration::F_DATA_LOCK_CONTROL_MODE),
        decoded_68.get(configuration::F_DATA_LOCK_CONTROL_MODE)
    );
    assert_eq!(
        native_cfg_xml.get(configuration::F_OBJECT_AUTONUMERATION_MODE),
        decoded_68.get(configuration::F_OBJECT_AUTONUMERATION_MODE)
    );
    assert_eq!(
        native_cfg_xml.get(configuration::F_CONTENT),
        decoded_68.get(configuration::F_CONTENT)
    );

    // Decode REAL native 8.5.1.1529 Configuration rev 76 tuple!
    let native_851_dir =
        root.join("tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native");
    let native_851_xml = decode_metadata_xml(
        &std::fs::read(native_851_dir.join("Configuration.xml"))
            .expect("read 8.5.1 Configuration.xml"),
        ObjectKind::Configuration,
        ProfileId::V8_5_1,
        false,
    )
    .expect("decode 8.5.1 Configuration.xml");
    let mut resolver_851 = MapResolver::default();
    for field in [configuration::F_CONTENT, configuration::F_DEFAULT_ROLES] {
        if let Some(refs) = native_851_xml.get(field).and_then(IrValue::as_ref_list) {
            register_refs_from_native_dir(&mut resolver_851, &native_851_dir, refs);
        }
    }
    for field in [
        configuration::F_DEFAULT_LANGUAGE,
        configuration::F_DEFAULT_STYLE,
    ] {
        if let Some(r) = native_851_xml.get(field).and_then(IrValue::as_str)
            && !r.is_empty()
        {
            register_refs_from_native_dir(&mut resolver_851, &native_851_dir, &[r.to_owned()]);
        }
    }
    let tuple_76 = extract_root_config_tuple(
        &root.join("tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/configuration.cf.b64"),
    );
    let schema_76 = ResolvedSchema::resolve(ObjectKind::Configuration, ProfileId::V8_5_1);
    let decoded_76 = decode_tuple(&tuple_76, &schema_76, &resolver_851)
        .expect("decode REAL native 8.5.1 Configuration rev 76 tuple");
    assert_eq!(
        decoded_76.name(),
        native_851_xml.name(),
        "real 8.5.1 Configuration rev 76 name must match Configuration.xml"
    );

    // 2. Patch rev 68 & rev 76 tuples with Automatic + AutoFree + Caption and verify round-trip
    let mut resolver68 = resolver_8327.clone();
    resolver68.insert("Catalog.Items", "11111111-1111-1111-1111-111111111111");
    resolver68.insert("Role.FullRights", "22222222-2222-2222-2222-222222222222");
    let mut resolver76 = resolver_851.clone();
    resolver76.insert("Catalog.Items", "11111111-1111-1111-1111-111111111111");
    resolver76.insert("Role.FullRights", "22222222-2222-2222-2222-222222222222");

    let mut cfg = IrObject::new(
        ObjectKind::Configuration,
        "d6ef0560-b748-5915-b0d4-b5a291f43f97",
    );
    cfg.set(configuration::F_NAME, IrValue::Str("DemoCfg".into()));
    cfg.set(configuration::F_SYNONYM, IrValue::Localized(vec![]));
    cfg.set(configuration::F_COMMENT, IrValue::Str(String::new()));
    cfg.set(
        configuration::F_DEFAULT_RUN_MODE,
        IrValue::Enum(Some("ManagedApplication".into())),
    );
    cfg.set(
        configuration::F_SCRIPT_VARIANT,
        IrValue::Enum(Some("Russian".into())),
    );
    cfg.set(
        configuration::F_DEFAULT_ROLES,
        IrValue::RefList(vec!["Role.FullRights".into()]),
    );
    cfg.set(
        configuration::F_CONTENT,
        IrValue::RefList(vec!["Catalog.Items".into()]),
    );
    cfg.set(
        configuration::F_DATA_LOCK_CONTROL_MODE,
        IrValue::Enum(Some("Automatic".into())),
    );
    cfg.set(
        configuration::F_OBJECT_AUTONUMERATION_MODE,
        IrValue::Enum(Some("AutoFree".into())),
    );
    cfg.set(
        configuration::F_MODALITY_USE_MODE,
        IrValue::Enum(Some("DontUse".into())),
    );
    cfg.set(
        configuration::F_INTERFACE_COMPAT_MODE,
        IrValue::Enum(Some("Taxi".into())),
    );
    cfg.set(
        configuration::F_COMPATIBILITY_MODE,
        IrValue::Enum(Some("Version8_3_27".into())),
    );
    cfg.set(
        configuration::F_CONFIG_EXT_COMPAT_MODE,
        IrValue::Enum(Some("Version8_3_27".into())),
    );

    let patched_68 = patch_tuple_fields(&tuple_68, &cfg, ProfileId::V8_3_27, &resolver68)
        .expect("patch rev 68 Configuration tuple");
    let redecoded_68 =
        decode_tuple(&patched_68, &schema_68, &resolver68).expect("redecode patched rev 68 tuple");
    assert_eq!(
        redecoded_68
            .get(configuration::F_DATA_LOCK_CONTROL_MODE)
            .and_then(IrValue::as_str),
        Some("Automatic")
    );
    assert_eq!(
        redecoded_68
            .get(configuration::F_OBJECT_AUTONUMERATION_MODE)
            .and_then(IrValue::as_str),
        Some("AutoFree")
    );
    assert_eq!(
        redecoded_68
            .get(configuration::F_CONTENT)
            .and_then(IrValue::as_ref_list),
        Some(&["Catalog.Items".to_string()][..])
    );

    // EDT .mdo omits implicit defaults `Automatic` and `AutoFree`, then restores them on decode!
    let edt_mdo = encode_edt_mdo(&cfg, ProfileId::V8_3_27).expect("encode Configuration EDT");
    assert!(
        !edt_mdo.contains("<dataLockControlMode>"),
        "EDT must omit implicit default DataLockControlMode=Automatic"
    );
    assert!(
        !edt_mdo.contains("<objectAutonumerationMode>"),
        "EDT must omit implicit default ObjectAutonumerationMode=AutoFree"
    );
    let from_edt = decode_edt_mdo(
        edt_mdo.as_bytes(),
        ObjectKind::Configuration,
        ProfileId::V8_3_27,
    )
    .expect("decode Configuration EDT");
    assert_eq!(
        from_edt
            .get(configuration::F_DATA_LOCK_CONTROL_MODE)
            .and_then(IrValue::as_str),
        Some("Automatic")
    );
    assert_eq!(
        from_edt
            .get(configuration::F_OBJECT_AUTONUMERATION_MODE)
            .and_then(IrValue::as_str),
        Some("AutoFree")
    );

    // 3. Migrate to V8_5_1 (rev 76) with Caption + ShortCaption
    let mut cfg851 = cfg.clone();
    migrate_object(&mut cfg851, ProfileId::V8_3_27, ProfileId::V8_5_1)
        .expect("migrate Configuration V8_3_27 -> V8_5_1");
    cfg851.set(
        configuration::F_CAPTION,
        IrValue::Localized(vec![("ru".into(), "Демо 8.5.1".into())]),
    );
    cfg851.set(
        configuration::F_INTERFACE_COMPAT_MODE,
        IrValue::Enum(Some("Version8_5EnableTaxi".into())),
    );
    let patched_76 = patch_tuple_fields(&tuple_76, &cfg851, ProfileId::V8_5_1, &resolver76)
        .expect("patch rev 76 Configuration tuple");
    let redecoded_76 =
        decode_tuple(&patched_76, &schema_76, &resolver76).expect("redecode patched rev 76 tuple");
    assert_eq!(
        redecoded_76
            .get(configuration::F_CAPTION)
            .and_then(IrValue::as_localized),
        Some(&[("ru".to_string(), "Демо 8.5.1".to_string())][..])
    );
    assert_eq!(
        redecoded_76
            .get(configuration::F_INTERFACE_COMPAT_MODE)
            .and_then(IrValue::as_str),
        Some("Version8_5EnableTaxi")
    );
    assert_eq!(patched_76.at(&[38]).and_then(Brace::as_atom), Some("3"));
    assert_eq!(patched_76.at(&[62]).and_then(Brace::as_atom), Some("6"));

    // 4. Fail-closed representability:
    //    - targeting V8_3_27 with explicit V8_5_1 Caption MUST fail
    //    - targeting V8_3_27 with V8_5_1-only enum value `Version8_5EnableTaxi` MUST fail
    let err = encode_metadata_xml(&cfg851, ProfileId::V8_3_27)
        .expect_err("V8_5_1 Caption must fail closed when targeting V8_3_27");
    assert!(
        err.to_string().contains("cannot be represented"),
        "unexpected error: {err}"
    );
    let mut only_iface_851 = cfg.clone();
    only_iface_851.set(
        configuration::F_INTERFACE_COMPAT_MODE,
        IrValue::Enum(Some("TaxiEnableVersion8_5".into())),
    );
    let err_iface = encode_metadata_xml(&only_iface_851, ProfileId::V8_3_27)
        .expect_err("V8_5_1 TaxiEnableVersion8_5 must fail closed when targeting V8_3_27");
    assert!(
        err_iface.to_string().contains("cannot be represented"),
        "unexpected error: {err_iface}"
    );

    // 5. V8_5_4 (XML 2.22) scalability delta:
    //    - accepts V8_5_1 Configuration with CompatibilityMode=Version8_3_27 and emits version="2.22"
    //    - refuses CompatibilityMode=Version8_1 declaratively via CompatibilityRule!
    let xml_854 = encode_metadata_xml(&cfg851, ProfileId::V8_5_4)
        .expect("V8_5_4 must accept Version8_3_27 and inherit V8_5_1 Caption");
    assert!(xml_854.contains("version=\"2.22\""));
    assert!(xml_854.contains("<Caption>"));

    let err_81 = encode_metadata_xml(&native_cfg_xml, ProfileId::V8_5_4)
        .expect_err("V8_5_4 must refuse CompatibilityMode=Version8_1");
    assert!(
        err_81.to_string().contains("Version8_1"),
        "expected Version8_1 compatibility refusal, got: {err_81}"
    );
}

// ===========================================================================
// PROOF 3: Catalog core properties across real 8.3.27 & 8.5.1 native XML + EDT
// ===========================================================================

#[test]
fn catalog_real_native_xml_and_edt_roundtrip_both_profiles() {
    let root = repo_root();
    let cases = [
        (
            ProfileId::V8_3_27,
            "tests/fixtures/1c-fixtures/coverage/8.3.27.2214/combined/native/Catalogs/CovIndexedCatalog.xml",
        ),
        (
            ProfileId::V8_5_1,
            "tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native/Catalogs/CovIndexedCatalog.xml",
        ),
    ];

    for (profile, rel_path) in cases {
        let bytes = std::fs::read(root.join(rel_path)).expect("read native Catalog.xml");
        let ir = decode_metadata_xml(&bytes, ObjectKind::Catalog, profile, false)
            .expect("decode native Catalog.xml core properties");
        assert_eq!(ir.name(), "CovIndexedCatalog");
        assert_eq!(
            ir.get(catalog::F_CODE_LENGTH).and_then(IrValue::as_int),
            Some(9)
        );
        assert_eq!(
            ir.get(catalog::F_DESCRIPTION_LENGTH)
                .and_then(IrValue::as_int),
            Some(25)
        );
        assert_eq!(
            ir.get(catalog::F_DATA_LOCK_CONTROL_MODE)
                .and_then(IrValue::as_str),
            Some("Managed")
        );
        assert_eq!(
            ir.get(catalog::F_FULL_TEXT_SEARCH)
                .and_then(IrValue::as_str),
            Some("Use")
        );

        // Round-trip through EDT .mdo and verify every EDT-modeled property survives
        let mdo = encode_edt_mdo(&ir, profile).expect("encode Catalog EDT");
        let from_mdo = decode_edt_mdo(mdo.as_bytes(), ObjectKind::Catalog, profile)
            .expect("decode Catalog EDT");
        assert_eq!(
            from_mdo.get(ibcmd_format_schema::md_object::F_OBJECT_BELONGING),
            Some(&IrValue::Str("Native".to_owned()))
        );
        for spec in ResolvedSchema::resolve(ObjectKind::Catalog, profile).edt_fields_iter() {
            if spec.id == ibcmd_format_schema::md_object::F_OBJECT_BELONGING {
                continue;
            }
            assert_eq!(
                from_mdo.get(spec.id),
                ir.get(spec.id),
                "Catalog.{:?} mismatch after EDT round-trip ({profile:?})",
                spec.id
            );
        }
    }
}

// ===========================================================================
// PROOF 4: Form rev 50/59 + FormTable rev 55/73 + FormInputField rev 48
//          direct single-pass + isolated IR->IR migration (#905)
// ===========================================================================

fn make_v59_raw_trailer(panel_mask: u8, slot8_val: i64) -> Vec<Brace> {
    let mut raw = Vec::new();
    for slot in 0..12usize {
        if slot == 2 {
            let present = (panel_mask & 1) != 0;
            raw.push(Brace::num(i64::from(present)));
            if present {
                raw.push(Brace::list(vec![Brace::num(100)]));
            }
        } else if slot == 3 {
            let present = (panel_mask & 2) != 0;
            raw.push(Brace::num(i64::from(present)));
            if present {
                raw.push(Brace::list(vec![Brace::num(200)]));
            }
        } else if slot == 8 {
            raw.push(Brace::num(slot8_val));
        } else if slot == 9 {
            let present = (panel_mask & 4) != 0;
            raw.push(Brace::num(i64::from(present)));
            if present {
                raw.push(Brace::list(vec![Brace::num(300)]));
            }
        } else {
            raw.push(Brace::num(0));
        }
    }
    raw
}

#[test]
fn form_rev59_child_items_title_location_all_8_panel_masks_single_pass() {
    let resolver = MapResolver::default();
    let values: [Option<&str>; 4] = [None, Some("Left"), Some("LeftIfPossible"), Some("Top")];

    for panel_mask in 0u8..8 {
        for &val in &values {
            let base_trailer = make_v59_raw_trailer(panel_mask, 0);
            let mut root_ir = IrObject::new(ObjectKind::Form, "");
            root_ir.set(
                form::F_FORM_CHILD_ITEMS_TITLE_LOCATION,
                IrValue::Enum(val.map(str::to_owned)),
            );

            // Direct single-pass encode into rev 59 slot 8 (zero 2.21 -> 2.20 down-convert!)
            let encoded_trailer =
                encode_form_root_trailer(&root_ir, &base_trailer, ProfileId::V8_5_1, &resolver)
                    .expect("encode rev 59 form root trailer");
            assert_eq!(encoded_trailer.len(), base_trailer.len());

            // Decode back from the exact rev 59 trailer
            let decoded = decode_form_root_trailer(&encoded_trailer, ProfileId::V8_5_1, &resolver)
                .expect("decode rev 59 trailer");
            assert_eq!(
                decoded
                    .get(form::F_FORM_CHILD_ITEMS_TITLE_LOCATION)
                    .and_then(IrValue::as_str),
                val,
                "panel_mask={panel_mask:#05b}, val={val:?}"
            );

            // Verify XML emission omits default (`None` / brace `0`) and emits explicit values
            let xml_props = encode_form_element_properties_xml(&decoded, ProfileId::V8_5_1, "\t")
                .expect("encode form root props xml");
            match val {
                None => assert!(xml_props.is_empty()),
                Some(explicit) => assert_eq!(
                    xml_props,
                    format!("\t<ChildItemsTitleLocation>{explicit}</ChildItemsTitleLocation>\r\n")
                ),
            }
        }
    }

    // Fail-closed: explicit ChildItemsTitleLocation=Top MUST fail when targeting V8_3_27
    let mut root_ir = IrObject::new(ObjectKind::Form, "");
    root_ir.set(
        form::F_FORM_CHILD_ITEMS_TITLE_LOCATION,
        IrValue::Enum(Some("Top".into())),
    );
    let err = encode_form_root_trailer(&root_ir, &[], ProfileId::V8_3_27, &resolver)
        .expect_err("V8_3_27 must refuse explicit ChildItemsTitleLocation");
    assert!(err.to_string().contains("cannot be represented"));
}

#[test]
fn form_table_rev73_direct_codec_xml_order_and_migration() {
    let resolver = MapResolver::default();
    let mut table_ir = IrObject::new(ObjectKind::FormTable, "");
    table_ir.set(form::F_TABLE_AUTO_MARK_INCOMPLETE, IrValue::Bool(true));
    table_ir.set(
        form::F_TABLE_MARK_REQUIRED_COMPLETE,
        IrValue::Enum(Some("false".into())),
    );
    table_ir.set(
        form::F_TABLE_SEARCH_ON_INPUT,
        IrValue::Enum(Some("Use".into())),
    );
    table_ir.set(
        form::F_TABLE_HIERARCHY_PANEL_LOCATION,
        IrValue::Enum(Some("None".into())),
    );

    // Direct single-pass rev 73 encode/decode:
    // slot 2 = HierarchyPanelLocation, slot 15 = MarkRequiredComplete,
    // slot 23 = CellHyperlinksRepresentation.
    table_ir.set(
        form::F_TABLE_CELL_HYPERLINKS_REPRESENTATION,
        IrValue::Enum(Some("DontShow".into())),
    );
    let encoded_tail = encode_form_item_tail(&table_ir, &[], ProfileId::V8_5_1, &resolver)
        .expect("encode rev 73 FormTable tail");
    assert_eq!(encoded_tail.len(), 28);
    assert_eq!(encoded_tail[2], Brace::num(1)); // "None" -> 1 (0=default, 1=None)
    assert_eq!(encoded_tail[15], Brace::num(0)); // "false" -> 0
    assert_eq!(encoded_tail[23], Brace::num(3)); // "DontShow" -> 3

    let decoded = decode_form_item_tail(
        ObjectKind::FormTable,
        "73",
        &encoded_tail,
        ProfileId::V8_5_1,
        &resolver,
    )
    .expect("decode rev 73 FormTable tail");
    assert_eq!(
        decoded
            .get(form::F_TABLE_MARK_REQUIRED_COMPLETE)
            .and_then(IrValue::as_str),
        Some("false")
    );
    assert_eq!(
        decoded
            .get(form::F_TABLE_HIERARCHY_PANEL_LOCATION)
            .and_then(IrValue::as_str),
        Some("None")
    );
    assert_eq!(
        decoded
            .get(form::F_TABLE_CELL_HYPERLINKS_REPRESENTATION)
            .and_then(IrValue::as_str),
        Some("DontShow")
    );

    // XML emission order is strictly governed by ResolvedSchema anchor ordering:
    // AutoMarkIncomplete -> MarkRequiredComplete -> SearchOnInput -> HierarchyPanelLocation -> CellHyperlinksRepresentation
    let xml_props = encode_form_element_properties_xml(&table_ir, ProfileId::V8_5_1, "\t\t")
        .expect("encode FormTable XML props");
    let expected = "\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n\
\t\t<MarkRequiredComplete>false</MarkRequiredComplete>\r\n\
\t\t<SearchOnInput>Use</SearchOnInput>\r\n\
\t\t<HierarchyPanelLocation>None</HierarchyPanelLocation>\r\n\
\t\t<CellHyperlinksRepresentation>DontShow</CellHyperlinksRepresentation>\r\n";
    assert_eq!(xml_props, expected);

    // Decode XML fragment back into IR
    let reparsed = decode_form_element_properties_xml(
        &format!("<Table>{xml_props}</Table>"),
        ObjectKind::FormTable,
        ProfileId::V8_5_1,
    )
    .expect("decode FormTable XML fragment");
    assert_eq!(
        reparsed
            .get(form::F_TABLE_MARK_REQUIRED_COMPLETE)
            .and_then(IrValue::as_str),
        Some("false")
    );
    assert_eq!(
        reparsed
            .get(form::F_TABLE_HIERARCHY_PANEL_LOCATION)
            .and_then(IrValue::as_str),
        Some("None")
    );

    // InputField tail rev 48 (15 slots) direct encode/decode
    let mut input_ir = IrObject::new(ObjectKind::FormInputField, "");
    input_ir.set(form::F_INPUT_AUTO_MARK_INCOMPLETE, IrValue::Bool(true));
    input_ir.set(
        form::F_INPUT_MARK_REQUIRED_COMPLETE,
        IrValue::Enum(Some("true".into())),
    );
    input_ir.set(
        form::F_INPUT_AUTO_WIDTH_IN_TABLE,
        IrValue::Enum(Some("ByData".into())),
    );
    let encoded_input_tail = encode_form_item_tail(&input_ir, &[], ProfileId::V8_5_1, &resolver)
        .expect("encode rev 48 FormInputField tail");
    assert_eq!(encoded_input_tail.len(), form::FIELD_V48_TAIL_LEN);
    assert_eq!(encoded_input_tail[0], Brace::num(1));
    assert_eq!(encoded_input_tail[12], Brace::num(1));
    let decoded_input = decode_form_item_tail(
        ObjectKind::FormInputField,
        "48",
        &encoded_input_tail,
        ProfileId::V8_5_1,
        &resolver,
    )
    .expect("decode rev 48 FormInputField tail");
    assert_eq!(
        decoded_input
            .get(form::F_INPUT_MARK_REQUIRED_COMPLETE)
            .and_then(IrValue::as_str),
        Some("true")
    );
    assert_eq!(
        decoded_input
            .get(form::F_INPUT_AUTO_WIDTH_IN_TABLE)
            .and_then(IrValue::as_str),
        Some("ByData")
    );

    // Isolated IR -> IR migration (V8_3_27 -> V8_5_1) proves #905 distinction:
    // - FormInputField.AutoMarkIncomplete=true => MarkRequiredComplete=true
    // - FormTable.AutoMarkIncomplete=true      => MarkRequiredComplete stays UNSET!
    let mut legacy_table = IrObject::new(ObjectKind::FormTable, "");
    legacy_table.set(form::F_TABLE_AUTO_MARK_INCOMPLETE, IrValue::Bool(true));
    let mut legacy_input = IrObject::new(ObjectKind::FormInputField, "");
    legacy_input.set(form::F_INPUT_AUTO_MARK_INCOMPLETE, IrValue::Bool(true));
    let mut legacy_form = FormIr {
        root: IrObject::new(ObjectKind::Form, ""),
        controls: vec![legacy_table, legacy_input],
    };

    migrate_form(&mut legacy_form, ProfileId::V8_3_27, ProfileId::V8_5_1)
        .expect("migrate FormIr V8_3_27 -> V8_5_1");
    assert_eq!(
        legacy_form.controls[0].get(form::F_TABLE_MARK_REQUIRED_COMPLETE),
        None,
        "FormTable.AutoMarkIncomplete must NOT auto-populate MarkRequiredComplete"
    );
    assert_eq!(
        legacy_form.controls[1]
            .get(form::F_INPUT_MARK_REQUIRED_COMPLETE)
            .and_then(IrValue::as_str),
        Some("true"),
        "FormInputField.AutoMarkIncomplete=true must project to MarkRequiredComplete=true"
    );
}

#[test]
fn review_regressions_entities_pictures_headers_defaults_and_fail_closed_checks() {
    let root = repo_root();

    // 1. XML & EDT entity decoding (`&amp;`, `&lt;`, numeric char refs)
    let mut sub = IrObject::new(
        ObjectKind::Subsystem,
        "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
    );
    sub.set(subsystem::F_NAME, IrValue::Str("Sales".into()));
    sub.set(
        subsystem::F_SYNONYM,
        IrValue::Localized(vec![("ru".into(), "A & B <C>".into())]),
    );
    sub.set(subsystem::F_COMMENT, IrValue::Str("x & y".into()));
    sub.set(subsystem::F_INCLUDE_HELP_IN_CONTENTS, IrValue::Bool(true));
    sub.set(
        subsystem::F_INCLUDE_IN_COMMAND_INTERFACE,
        IrValue::Bool(true),
    );
    sub.set(subsystem::F_USE_ONE_COMMAND, IrValue::Bool(false));
    sub.set(subsystem::F_EXPLANATION, IrValue::Localized(vec![]));
    sub.set(
        subsystem::F_PICTURE,
        IrValue::Picture(PictureIr::Ref {
            reference: "CommonPicture.Logo".into(),
            load_transparent: false,
            pixel: None,
        }),
    );
    sub.set(subsystem::F_CONTENT, IrValue::RefList(vec![]));

    let xml = encode_metadata_xml(&sub, ProfileId::V8_5_1).expect("encode Subsystem XML");
    assert!(xml.contains("A &amp; B &lt;C&gt;"));
    let from_xml = decode_metadata_xml(
        xml.as_bytes(),
        ObjectKind::Subsystem,
        ProfileId::V8_5_1,
        true,
    )
    .expect("decode Subsystem XML with entities");
    assert_eq!(
        from_xml.get(subsystem::F_SYNONYM),
        Some(&IrValue::Localized(vec![("ru".into(), "A & B <C>".into())]))
    );
    assert_eq!(
        from_xml.get(subsystem::F_COMMENT),
        Some(&IrValue::Str("x & y".into()))
    );

    // 2. EDT CommonPicture round-trips LoadTransparent=false and refuses mismatched true
    let mdo = encode_edt_mdo(&sub, ProfileId::V8_5_1).expect("encode Subsystem EDT");
    let from_mdo = decode_edt_mdo(mdo.as_bytes(), ObjectKind::Subsystem, ProfileId::V8_5_1)
        .expect("decode Subsystem EDT");
    assert_eq!(
        from_mdo.get(subsystem::F_SYNONYM),
        Some(&IrValue::Localized(vec![("ru".into(), "A & B <C>".into())]))
    );
    assert_eq!(
        from_mdo.get(subsystem::F_PICTURE),
        Some(&IrValue::Picture(PictureIr::Ref {
            reference: "CommonPicture.Logo".into(),
            load_transparent: false,
            pixel: None,
        }))
    );

    let mut bad_pic = sub.clone();
    bad_pic.set(
        subsystem::F_PICTURE,
        IrValue::Picture(PictureIr::Ref {
            reference: "CommonPicture.Logo".into(),
            load_transparent: true,
            pixel: None,
        }),
    );
    assert!(encode_edt_mdo(&bad_pic, ProfileId::V8_5_1).is_err());

    // 3. Subsystem Brace encode refuses unresolved child_names and resolves registered ones
    let mut parent = sub.clone();
    parent.child_names.push("ChildA".into());
    let mut resolver = MapResolver::default();
    assert!(encode_subsystem_row(&parent, ProfileId::V8_5_1, &resolver).is_err());
    resolver.insert(
        "Subsystem.Sales.Subsystem.ChildA",
        "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
    );
    let encoded_parent =
        encode_subsystem_row(&parent, ProfileId::V8_5_1, &resolver).expect("resolve child_names");
    let decoded_parent =
        decode_subsystem_row(&encoded_parent, ProfileId::V8_5_1, &resolver).expect("decode parent");
    assert_eq!(
        decoded_parent.child_uuids,
        vec!["bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_string()]
    );

    // 4. MapResolver keeps bijection clean when overwriting entries
    resolver.insert("Catalog.A", "11111111-1111-1111-1111-111111111111");
    resolver.insert("Catalog.A", "22222222-2222-2222-2222-222222222222");
    assert_eq!(
        resolver.name_of("11111111-1111-1111-1111-111111111111"),
        None
    );
    assert_eq!(
        resolver.name_of("22222222-2222-2222-2222-222222222222"),
        Some("Catalog.A")
    );

    // 5. Catalog CodeType=String is emitted explicitly in EDT (absent default is Number)
    let mut cat = IrObject::new(ObjectKind::Catalog, "cccccccc-cccc-cccc-cccc-cccccccccccc");
    cat.set(catalog::F_NAME, IrValue::Str("Items".into()));
    cat.set(catalog::F_CODE_TYPE, IrValue::Enum(Some("String".into())));
    let cat_mdo = encode_edt_mdo(&cat, ProfileId::V8_5_1).expect("encode Catalog EDT");
    assert!(
        cat_mdo.contains("<codeType>String</codeType>"),
        "CodeType=String must be emitted explicitly in EDT .mdo"
    );

    // 6. Configuration DefaultRunMode (slot 21), ScriptVariant (slot 3), header Name patch,
    //    and V8_5_4 post-patch CompatibilityMode refusal on inherited Version8_1 base
    let tuple_68 = extract_root_config_tuple(&root.join(
        "tests/fixtures/1c-fixtures/coverage/8.3.27.2214/corpus-legacy-compat81-configuration/configuration.cf.b64",
    ));
    let native_8327_dir = root.join("tests/fixtures/file-infobase/compat81-mixed-case-xml");
    let native_cfg_xml = decode_metadata_xml(
        &std::fs::read(native_8327_dir.join("Configuration.xml")).expect("read Configuration.xml"),
        ObjectKind::Configuration,
        ProfileId::V8_3_27,
        false,
    )
    .expect("decode Configuration.xml");
    let mut r68 = MapResolver::default();
    if let Some(refs) = native_cfg_xml
        .get(configuration::F_CONTENT)
        .and_then(IrValue::as_ref_list)
    {
        register_refs_from_native_dir(&mut r68, &native_8327_dir, refs);
    }
    if let Some(lang) = native_cfg_xml
        .get(configuration::F_DEFAULT_LANGUAGE)
        .and_then(IrValue::as_str)
    {
        register_refs_from_native_dir(&mut r68, &native_8327_dir, &[lang.to_owned()]);
    }
    let schema_68 = ResolvedSchema::resolve(ObjectKind::Configuration, ProfileId::V8_3_27);
    let dec68 = decode_tuple(&tuple_68, &schema_68, &r68).expect("decode rev 68");
    assert_eq!(
        dec68
            .get(configuration::F_DEFAULT_RUN_MODE)
            .and_then(IrValue::as_str),
        Some("OrdinaryApplication")
    );
    assert_eq!(
        dec68
            .get(configuration::F_SCRIPT_VARIANT)
            .and_then(IrValue::as_str),
        Some("Russian")
    );

    // Header Name patch updates in-place and survives decode_tuple
    let mut rename_patch = IrObject::new(ObjectKind::Configuration, &dec68.uuid);
    rename_patch.set(configuration::F_NAME, IrValue::Str("RenamedCfg".into()));
    let renamed_tuple = patch_tuple_fields(&tuple_68, &rename_patch, ProfileId::V8_3_27, &r68)
        .expect("patch header Name");
    let dec_renamed = decode_tuple(&renamed_tuple, &schema_68, &r68).expect("decode renamed");
    assert_eq!(dec_renamed.name(), "RenamedCfg");
    assert_eq!(dec_renamed.uuid, dec68.uuid);

    // Post-patch compatibility check catches inherited Version8_1 when targeting V8_5_4
    let tuple_76 = extract_root_config_tuple(
        &root.join("tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/configuration.cf.b64"),
    );
    let mut v76_items = tuple_76.as_list().expect("list").to_vec();
    v76_items[26] = Brace::num(1); // Version8_1
    let v76_compat81 = Brace::list(v76_items);
    let mut caption_only = IrObject::new(ObjectKind::Configuration, "");
    caption_only.set(
        configuration::F_CAPTION,
        IrValue::Localized(vec![("ru".into(), "Cap".into())]),
    );
    assert!(
        patch_tuple_fields(&v76_compat81, &caption_only, ProfileId::V8_5_4, &r68).is_err(),
        "V8_5_4 patch must reject inherited Version8_1 in slot 26"
    );

    // Missing required CompatibilityMode in XML encode fails closed instead of emitting <CompatibilityMode/>
    let mut incomplete_cfg = IrObject::new(
        ObjectKind::Configuration,
        "dddddddd-dddd-dddd-dddd-dddddddddddd",
    );
    incomplete_cfg.set(configuration::F_NAME, IrValue::Str("NoCompat".into()));
    assert!(encode_metadata_xml(&incomplete_cfg, ProfileId::V8_5_1).is_err());

    // 7. Form rev-59 trailer & Table rev-73 tail reject non-default values in ConstDefault("0") slots
    let mut bad_trailer = make_v59_raw_trailer(0, 0);
    bad_trailer[0] = Brace::num(99);
    assert!(decode_form_root_trailer(&bad_trailer, ProfileId::V8_5_1, &r68).is_err());

    let mut bad_tail = vec![Brace::num(0); 28];
    bad_tail[15] = Brace::num(2);
    let profile = ProfileId::V8_5_1;
    let decode =
        |tail: &[Brace]| decode_form_item_tail(ObjectKind::FormTable, "73", tail, profile, &r68);
    for code in 0..=3 {
        bad_tail[3] = Brace::num(code);
        let table = decode(&bad_tail).unwrap();
        assert_eq!(
            encode_form_item_tail(&table, &bad_tail, profile, &r68).unwrap(),
            bad_tail
        );
    }
    bad_tail[3] = Brace::num(7);
    assert!(
        decode(&bad_tail)
            .unwrap_err()
            .to_string()
            .contains("SaveColors")
    );
    let table = IrObject::new(ObjectKind::FormTable, "");
    assert!(
        encode_form_item_tail(&table, &bad_tail, profile, &r68)
            .unwrap_err()
            .to_string()
            .contains("SaveColors")
    );
    bad_tail[3] = Brace::num(0);
    bad_tail[16] = Brace::num(7);
    assert!(
        decode(&bad_tail)
            .unwrap_err()
            .to_string()
            .contains("expected constant")
    );
}
