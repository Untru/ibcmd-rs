use super::*;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::{
    brace::{Brace, parse_row_strict},
    service_cache::{CACHE_E05C0074, rows},
};
use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Case {
    Groups,
    GroupsAndCommands,
    Compact,
}

pub(super) fn append_source(
    case: Case,
    fixtures: &Path,
    source: &Path,
    modern: bool,
    mixed: bool,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    if case == Case::Compact {
        initial_commands::append(fixtures, source, modern, mixed, configuration, files);
        return;
    }
    let corpus = fixtures.join(format!(
        "../1c-fixtures/coverage/{}/combined/native",
        if modern { "8.5.1.1529" } else { "8.3.27.2214" }
    ));
    for (kind, folder, count) in [
        ("CommandGroup", "CommandGroups", 6),
        ("CommonCommand", "CommonCommands", 16),
    ] {
        if case == Case::Groups && kind == "CommonCommand" {
            continue;
        }
        let mut paths = std::fs::read_dir(corpus.join(folder))
            .unwrap()
            .map(|p| p.unwrap().path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "xml"))
            .collect::<Vec<_>>();
        paths.sort();
        assert_eq!(paths.len(), count);
        for path in paths {
            let xml = std::fs::read(&path).unwrap();
            let doc = MetadataXml::parse(&xml).unwrap();
            let name = doc
                .object()
                .unwrap()
                .child("Properties")
                .unwrap()
                .child_text("Name")
                .unwrap();
            *configuration = String::from_utf8(std::mem::take(configuration))
                .unwrap()
                .replace(
                    "</ChildObjects>",
                    &format!("<{kind}>{name}</{kind}></ChildObjects>"),
                )
                .into_bytes();
            files.push((
                source.join(folder).join(path.file_name().unwrap()),
                Arc::new(xml),
            ));
        }
    }
}

fn source(profile: BootstrapProfile, case: Option<Case>, mixed: bool) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        None,
        SourceAdditions {
            commands: case,
            ..Default::default()
        },
    )
    .0
}

fn caches(
    plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan,
) -> BTreeMap<String, Vec<u8>> {
    plan.params
        .iter()
        .filter(|r| r.name.ends_with(".si"))
        .map(|r| (r.name.clone(), inflate(&r.bytes).unwrap()))
        .collect()
}

#[test]
fn initial_command_cohorts_match_measured_native_command_cache_and_exact_scope() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mixed in [false, true] {
            let options = BootstrapOptions {
                profile,
                ..options()
            };
            let before = plan(&source(profile, None, mixed), &options).unwrap();
            let groups = plan(&source(profile, Some(Case::Groups), mixed), &options).unwrap();
            let commands = plan(
                &source(profile, Some(Case::GroupsAndCommands), mixed),
                &options,
            )
            .unwrap();
            for after in [&groups, &commands] {
                assert_eq!(after.schema.to_text(), before.schema.to_text());
                assert_eq!(after.names, before.names);
                assert_eq!(after.created_tables, before.created_tables);
                assert_eq!(after.initial_rows, before.initial_rows);
            }
            let old = caches(&before);
            let group = caches(&groups);
            let command = caches(&commands);
            for (old, new, changed) in [
                (
                    &old,
                    &group,
                    vec![rows::REGISTRY, rows::HELP_PROPS, CACHE_E05C0074],
                ),
                (&group, &command, vec![rows::REGISTRY, CACHE_E05C0074]),
            ] {
                assert_eq!(new.len(), 16);
                assert_eq!(
                    new.iter()
                        .filter(|(k, v)| old[*k] != **v)
                        .map(|(k, _)| k.as_str())
                        .collect::<Vec<_>>(),
                    changed
                );
            }
            assert_eq!(
                format!("{:x}", Sha256::digest(&group[CACHE_E05C0074])),
                "af44cd373b60b6bc846a77ed90ed97d03e60acaf3a4aed81d6af576d5582b571"
            );
            assert_eq!(
                format!("{:x}", Sha256::digest(&command[CACHE_E05C0074])),
                "79c40fa142ed6b95c2e8a3f39d67286c1f6c9ab8c5febabfb0ffea64132ff29e"
            );
            let old_help = HelpProps::parse(&old[rows::HELP_PROPS]).unwrap();
            let help = HelpProps::parse(&group[rows::HELP_PROPS]).unwrap();
            assert_eq!(help.entries.len(), old_help.entries.len() + 6);
            for entry in &old_help.entries {
                assert!(help.entries.contains(entry));
            }
            let registry = ibcmd_restructure_engine::si::parse(&group[rows::REGISTRY]).unwrap();
            let group_ids = registry
                .records
                .iter()
                .filter(|r| {
                    ibcmd_restructure_engine::restructure::caches::root::kind_of_class(
                        &registry.classes[r.kind],
                    ) == Some("CommandGroup")
                })
                .map(|r| r.uuid.as_str())
                .collect::<Vec<_>>();
            let mut insertion = Vec::new();
            for kind in ["Catalog", "Document"] {
                insertion.extend(
                    registry
                        .records
                        .iter()
                        .filter(|r| {
                            ibcmd_restructure_engine::restructure::caches::root::kind_of_class(
                                &registry.classes[r.kind],
                            ) == Some(kind)
                        })
                        .map(|r| r.uuid.as_str()),
                );
            }
            insertion.extend(group_ids);
            insertion.push(ibcmd_metadata_model::metadata_model::brace::NIL_UUID);
            let order =
                ibcmd_restructure_engine::restructure::caches::order::iteration_order(insertion)
                    .unwrap();
            assert_eq!(
                help.entries
                    .iter()
                    .map(|e| e.key.as_str())
                    .collect::<Vec<_>>(),
                order
            );
        }
    }
}

#[test]
fn initial_command_typed_values_and_auxiliary_guards() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let input = source(profile, Some(Case::Compact), true);
        let output = plan(&input, &options).unwrap();
        let cached = caches(&output);
        let commands = HelpProps::parse(&cached[CACHE_E05C0074]).unwrap();
        let help = HelpProps::parse(&cached[rows::HELP_PROPS]).unwrap();
        let id = |base, offset| Uuid::from_u128(base + offset).to_string();
        let named = &commands
            .entries
            .iter()
            .find(|r| r.key == id(initial_commands::COMMAND_BASE, 1))
            .unwrap()
            .props;
        let prop = |key| named.iter().find(|(k, _)| k == key).map(|(_, value)| value);
        let parsed = |s: &str| parse_row_strict(s.as_bytes()).unwrap();
        assert_eq!(
            prop("2"),
            Some(&parsed(
                r##"{"#",69cf4251-8759-11d5-bf7e-0050bae2bc79,1,{0,116,12}}"##
            ))
        );
        assert_eq!(
            prop("3"),
            Some(&parsed(
                r##"{"#",e6f51714-91cb-4dce-94fe-90ae3e3e1ad1,{4,1,{-13},"",-1,-1,0,0,""}}"##
            ))
        );
        assert_eq!(prop("4"), Some(&parsed(r#"{"N",0}"#)));
        assert_eq!(prop("6"), Some(&parsed(r#"{"N",1}"#)));
        assert_eq!(prop("7"), Some(&parsed(r#"{"B",1}"#)));
        assert_eq!(
            prop("8"),
            Some(&parsed(&format!(
                r##"{{"#",63dda45f-7afe-460a-8044-603c19866864,{{1,{}}}}}"##,
                id(initial_commands::GROUP_BASE, 1)
            )))
        );
        let opaque = commands
            .entries
            .iter()
            .find(|r| r.key == id(initial_commands::COMMAND_BASE, 2))
            .unwrap();
        assert_eq!(
            opaque.props.iter().find(|(k, _)| k == "5").unwrap().1,
            parsed(&format!(
                r##"{{"#",f5c65050-3bbb-11d5-b988-0050bae0a95d,{{"Pattern",{{"#",{}}}}}}}"##,
                initial_commands::OPAQUE_TYPE
            ))
        );
        assert!(help.entries.iter().any(|r| {
            r.key == id(initial_commands::GROUP_BASE, 2)
                && r.props
                    .iter()
                    .any(|(k, v)| k == "14" && v.as_list().is_some())
        }));
        let native = id(initial_commands::COMMAND_BASE, 0);
        let command = id(initial_commands::COMMAND_BASE, 2);
        let group = id(initial_commands::GROUP_BASE, 2);
        let module = format!("{native}.2");
        assert!(output.asset_rows.contains(&module));
        let picture = format!("{}.0", id(initial_commands::PICTURE_ID, 0));
        assert!(output.asset_rows.contains(&picture));
        for row in [
            format!("{native}.0"),
            format!("{native}.1"),
            format!("{group}.2"),
        ] {
            let mut bad = input.clone();
            bad.staged_rows
                .insert(row, input.staged_rows[&module].clone());
            regenerate_versions(&mut bad);
            assert!(plan(&bad, &options).is_err());
        }
        let mut corrupt = input.clone();
        corrupt
            .staged_rows
            .insert(module, deflate(b"{bad-module}").unwrap());
        assert!(plan(&corrupt, &options).is_err());
        for (owner, original, replacement) in [
            (&command, initial_commands::OPAQUE_TYPE, "not-a-uuid"),
            (
                &command,
                initial_commands::OPAQUE_TYPE,
                ibcmd_metadata_model::metadata_model::brace::NIL_UUID,
            ),
            (
                &group,
                initial_commands::OPAQUE_PICTURE,
                ibcmd_metadata_model::metadata_model::brace::NIL_UUID,
            ),
            (
                &command,
                &id(initial_commands::GROUP_BASE, 2),
                "00000000-0000-0000-0000-000000a90103",
            ),
        ] {
            let mut bad = input.clone();
            let plain = String::from_utf8(inflate(&input.staged_rows[owner]).unwrap()).unwrap();
            let changed = plain.replace(original, replacement);
            assert_ne!(plain, changed);
            bad.staged_rows
                .insert(owner.clone(), deflate(changed.as_bytes()).unwrap());
            assert!(plan(&bad, &options).is_err(), "{owner}/{replacement}");
        }
        // A field omitted by the tolerant exporter must still fail AST identity.
        let mut bad = input.clone();
        let mut descriptor =
            parse_row_strict(&inflate(&input.staged_rows[&native]).unwrap()).unwrap();
        if let Brace::List(items) = &mut descriptor {
            items.push(Brace::num(99));
        }
        bad.staged_rows.insert(
            native,
            deflate(&ibcmd_restructure::brace::serialize_row(&descriptor)).unwrap(),
        );
        assert!(plan(&bad, &options).is_err());
    }
}

const TEMPLATE_COMMAND: &str = "e407f492-c424-5390-aa3f-4ffb650c3809";

pub(super) fn physical_command(profile: BootstrapProfile, id: &str) -> String {
    let build = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1150",
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
    };
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{build}/corpus-catalog-pictures/native/Catalogs/CovCatalogPictureTemplate.xml"
    ));
    let text = std::fs::read_to_string(sample).unwrap();
    text.split_once("<ChildObjects>")
        .unwrap()
        .1
        .split_once("</ChildObjects>")
        .unwrap()
        .0
        .replace(TEMPLATE_COMMAND, id)
        .replace("ProbeCommand", "RenamedCommand")
}

#[test]
fn catalog_inline_commands_have_no_physical_fields() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let build = |enabled: bool| {
            source_with_additions(
                profile,
                false,
                Some(1),
                false,
                None,
                SourceAdditions {
                    catalog_command: enabled.then_some(TEMPLATE_COMMAND),
                    ..Default::default()
                },
            )
            .0
        };
        let baseline = plan(&build(false), &opts).unwrap();
        let input = build(true);
        let prior = input.staged_rows.clone();
        let planned = plan(&input, &opts).unwrap();
        assert_eq!(input.staged_rows, prior);
        assert_eq!(planned.schema.to_text(), baseline.schema.to_text());
        assert_eq!(planned.names, baseline.names);
        let old = caches(&baseline);
        let new = caches(&planned);
        for (name, data) in &new {
            assert_eq!(
                old[name] != *data,
                matches!(name.as_str(), rows::REGISTRY | CACHE_E05C0074),
                "{name}"
            );
        }
        let registry = ibcmd_restructure_engine::si::parse(&new[rows::REGISTRY]).unwrap();
        let owner = descriptor_names(&input, "Catalog").remove(0);
        let id = "e407f492-c424-5390-aa3f-4ffb650c3809";
        let command = registry.records.iter().find(|r| r.uuid == id).unwrap();
        assert_eq!(command.parent, owner);
        assert!(String::from_utf8_lossy(&new[CACHE_E05C0074]).contains(id));
        let mut conflict = input.clone();
        let before = String::from_utf8(inflate(&conflict.staged_rows[&owner]).unwrap()).unwrap();
        let changed = before.replace(id, &owner);
        assert_ne!(before, changed);
        conflict
            .staged_rows
            .insert(owner, deflate(changed.as_bytes()).unwrap());
        regenerate_versions(&mut conflict);
        assert!(plan(&conflict, &opts).is_err());
    }
}

// All three Data1 values share a bucket. The measured mixed owner traversal
// inserts Catalog, Document, InformationRegister, so the map emits the reverse.
const CATALOG: &str = "e407f490-c424-5390-aa3f-4ffb650c3809";
const DOCUMENT: &str = "a107f490-8592-41ec-bbdd-b0a94c7b3648";
const REGISTER: &str = "7e6d9780-c73d-5a3f-aaa9-6033284b30ec";

fn mixed_owners(profile: BootstrapProfile) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        Some(1),
        true,
        None,
        SourceAdditions {
            catalog_command: Some(CATALOG),
            document_command: Some(DOCUMENT),
            information_registers: Some(information_register_source::Case::Types),
            register_command: true,
            ..Default::default()
        },
    )
    .0
}

#[test]
fn mixed_inline_command_properties_match_the_complete_shared_bucket() {
    let entry = |id: &str, picture: &str| {
        concat!(
            r##"ID,3,0,{"#",3f1668bb-0138-4e30-bfd7-f2112c568774,{2,ID,078a6af8-d22c-4248-9c33-7e90075a3d2c}},"##,
            r##"3,{"#",e6f51714-91cb-4dce-94fe-90ae3e3e1ad1,{4,1,{0,PICTURE},"",-1,-1,1,0,""}},"##,
            r##"8,{"#",63dda45f-7afe-460a-8044-603c19866864,{1,cb50f5c0-8013-4262-93a2-f0db379d6b6b}}"##,
        )
            .replace("ID", id)
            .replace("PICTURE", picture)
    };
    let goto = "3b2a508b-f36e-4e0b-9dc0-70b2b56276a9";
    let row = format!(
        "{{0,{{3,{},{},{}}}}}",
        entry(REGISTER, "6b322d7c-3fa2-437d-b311-fd70c4c7ed46"),
        entry(DOCUMENT, goto),
        entry(CATALOG, goto),
    );
    let expected =
        ibcmd_restructure::brace::serialize_row(&parse_row_strict(row.as_bytes()).unwrap());
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let input = mixed_owners(profile);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let planned = plan(&input, &opts).unwrap();
        let rows = caches(&planned);
        let registry = ibcmd_restructure_engine::si::parse(&rows[rows::REGISTRY]).unwrap();
        for (kind, id, class) in [
            ("Catalog", CATALOG, "4fe87c89-9ad4-43f6-9fdb-9dc83b3879c6"),
            ("Document", DOCUMENT, "b544fc6a-2ba3-4885-8fb2-cb289fb6d65e"),
        ] {
            let record = &registry.records[registry.index_of(id).unwrap()];
            assert_eq!(record.parent, descriptor_names(&input, kind)[0]);
            assert_eq!(registry.classes[record.kind], class);
        }
        assert_eq!(
            std::str::from_utf8(&rows[CACHE_E05C0074]).unwrap(),
            std::str::from_utf8(&expected).unwrap(),
        );
    }
}

#[test]
fn mixed_inline_command_modules_require_a_verified_physical_owner_and_payload() {
    let payload =
        ibcmd_module_blob::pack_module_blob_bytes_base_free(initial_commands::MODULE, None)
            .unwrap()
            .blob;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = mixed_owners(profile);
        let baseline = plan(&input, &opts).unwrap();
        for id in [CATALOG, DOCUMENT] {
            input.staged_rows.insert(format!("{id}.2"), payload.clone());
        }
        regenerate_versions(&mut input);
        let staged = input.staged_rows.clone();
        let output = plan(&input, &opts).unwrap();
        assert_eq!(input.staged_rows, staged);
        for id in [CATALOG, DOCUMENT] {
            assert!(output.asset_rows.contains(&format!("{id}.2")));
        }
        assert_eq!(output.names, baseline.names);
        assert_eq!(output.schema.to_text(), baseline.schema.to_text());
        assert_eq!(caches(&output), caches(&baseline));

        for (key, value) in [
            (format!("{REGISTER}.2"), payload.clone()),
            (format!("{TEMPLATE_COMMAND}.2"), payload.clone()),
            (format!("{CATALOG}.1"), payload.clone()),
            (format!("{DOCUMENT}.2"), deflate(b"{bad-module}").unwrap()),
            (format!("{CATALOG}.2"), [payload.as_slice(), b"x"].concat()),
        ] {
            let mut bad = input.clone();
            bad.staged_rows.insert(key.clone(), value);
            regenerate_versions(&mut bad);
            assert!(plan(&bad, &opts).is_err(), "{key}");
        }
    }
}
