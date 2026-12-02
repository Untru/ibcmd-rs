use super::*;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::brace::{Brace, parse_row_strict};
use ibcmd_restructure::service_cache::{CACHE_E05C0074, rows};
use ibcmd_restructure_engine::restructure::caches::{help_props::HelpProps, root::kind_of_class};

fn append(configuration: &mut Vec<u8>, name: &str) {
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace(
            "</ChildObjects>",
            &format!("<CommonCommand>{name}</CommonCommand></ChildObjects>"),
        )
        .into_bytes();
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    properties: bool,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/CommonCommands"
    ));
    let mut paths = std::fs::read_dir(&public)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
        .collect::<Vec<_>>();
    paths.sort();
    assert_eq!(paths.len(), 16);
    for path in paths {
        append(configuration, path.file_stem().unwrap().to_str().unwrap());
        files.push((
            source
                .join("CommonCommands")
                .join(path.file_name().unwrap()),
            Arc::new(std::fs::read(path).unwrap()),
        ));
    }
    if !properties {
        return;
    }
    let template = std::fs::read_to_string(public.join("CovTemplate.xml")).unwrap();
    let xml = MetadataXml::parse(template.as_bytes()).unwrap();
    let original = xml.object().unwrap().attr("uuid").unwrap();
    let variants: &[(&str, &[(&str, &str)])] = &[
        (
            "CovBootstrapCommandText",
            &[(
                "<Representation>Auto</Representation>",
                "<Representation>Text</Representation>",
            )],
        ),
        (
            "CovBootstrapCommandShortcut",
            &[("<Shortcut/>", "<Shortcut>Ctrl+Shift+F5</Shortcut>")],
        ),
        (
            "CovBootstrapCommandPicture",
            &[(
                "<Picture/>",
                "<Picture><xr:Ref>StdPicture.Print</xr:Ref><xr:LoadTransparent>false</xr:LoadTransparent></Picture>",
            )],
        ),
        (
            "CovBootstrapCommandCommonPicture",
            &[(
                "<Picture/>",
                "<Picture><xr:Ref>CommonPicture.ResourcePicture</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent></Picture>",
            )],
        ),
        (
            "CovBootstrapCommandParam",
            &[
                (
                    "<CommandParameterType/>",
                    "<CommandParameterType><v8:Type>cfg:DocumentRef.CovRecorder</v8:Type></CommandParameterType>",
                ),
                (
                    "<ParameterUseMode>Single</ParameterUseMode>",
                    "<ParameterUseMode>Multiple</ParameterUseMode>",
                ),
            ],
        ),
        (
            "CovBootstrapCommandDisable",
            &[(
                "<OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>",
                "<OnMainServerUnavalableBehavior>MakeDisable</OnMainServerUnavalableBehavior>",
            )],
        ),
        (
            "CovBootstrapCommandKeep",
            &[(
                "<OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior>",
                "<OnMainServerUnavalableBehavior>DontChangeBehavior</OnMainServerUnavalableBehavior>",
            )],
        ),
    ];
    // Synthetic test identities; extra values are checked against the
    // independent native property grammar and the derived local type ID.
    for (index, (name, changes)) in variants.iter().enumerate() {
        let identity = Uuid::from_u128(0xfcde000 + index as u128).to_string();
        let mut xml = template
            .replace(original, &identity)
            .replace("<Name>CovTemplate</Name>", &format!("<Name>{name}</Name>"));
        for (a, b) in *changes {
            assert_eq!(xml.matches(a).count(), 1);
            xml = xml.replace(a, b);
        }
        append(configuration, name);
        files.push((
            source.join("CommonCommands").join(format!("{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
}

fn cohort(profile: BootstrapProfile, commands: Option<bool>) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            registry_cohort: Some(false),
            common_form: true,
            common_resources: Some(common_resources::Case::Mixed),
            command_group_cohort: Some(false),
            common_command_cohort: commands,
            ..Default::default()
        },
    )
}

#[test]
fn measured_common_commands_publish_exact_properties_and_preserve_group_help() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let before = plan(&cohort(profile, None), &options).unwrap();
        for extra in [false, true] {
            let input = cohort(profile, Some(extra));
            let after = plan(&input, &options).unwrap_or_else(|err| panic!("{profile:?}: {err:#}"));
            assert_eq!(after.names, before.names);
            assert_eq!(after.schema.to_text(), before.schema.to_text());
            assert_eq!(after.initial_rows, before.initial_rows);
            let caches=|p:&ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| -> BTreeMap<String,Vec<u8>> {
                p.params.iter().filter(|r|r.name.ends_with(".si")).map(|r|(r.name.clone(),inflate(&r.bytes).unwrap())).collect()
            };
            let old = caches(&before);
            let new = caches(&after);
            let changed = new
                .iter()
                .filter(|(k, v)| old[*k] != **v)
                .map(|(k, _)| k.as_str())
                .collect::<Vec<_>>();
            assert_eq!(changed, [rows::REGISTRY, CACHE_E05C0074]);
            if !extra {
                assert_eq!(
                    format!("{:x}", Sha256::digest(&new[CACHE_E05C0074])),
                    "79c40fa142ed6b95c2e8a3f39d67286c1f6c9ab8c5febabfb0ffea64132ff29e"
                );
            }
            let registry = ibcmd_restructure_engine::si::parse(&new[rows::REGISTRY]).unwrap();
            let owners = registry
                .records
                .iter()
                .filter(|r| kind_of_class(&registry.classes[r.kind]) == Some("CommonCommand"))
                .collect::<Vec<_>>();
            assert_eq!(owners.len(), if extra { 23 } else { 16 });
            let cache = HelpProps::parse(&new[CACHE_E05C0074]).unwrap();
            for owner in &owners {
                let props = &cache
                    .entries
                    .iter()
                    .find(|e| e.key == owner.uuid)
                    .unwrap()
                    .props;
                assert_eq!(props.first().unwrap().0, "0");
                assert_eq!(props.last().unwrap().0, "8");
                let value = |id: &str| props.iter().find(|(k, _)| k == id).map(|(_, v)| v);
                let parsed = |text: &str| parse_row_strict(text.as_bytes()).unwrap();
                match owner.name.as_str() {
                    "CovBootstrapCommandText" => assert_eq!(value("4"), Some(&parsed("{\"N\",0}"))),
                    "CovBootstrapCommandShortcut" => assert_eq!(
                        value("2"),
                        Some(&parsed(
                            "{\"#\",69cf4251-8759-11d5-bf7e-0050bae2bc79,1,{0,116,12}}"
                        ))
                    ),
                    "CovBootstrapCommandPicture" => assert_eq!(
                        value("3"),
                        Some(&parsed(
                            "{\"#\",e6f51714-91cb-4dce-94fe-90ae3e3e1ad1,{4,1,{-13},\"\",-1,-1,0,0,\"\"}}"
                        ))
                    ),
                    "CovBootstrapCommandCommonPicture" => assert_eq!(
                        value("3"),
                        Some(&parsed(
                            "{\"#\",e6f51714-91cb-4dce-94fe-90ae3e3e1ad1,{4,1,{0,00000000-0000-0000-0000-000000000100},\"\",-1,-1,1,0,\"\"}}"
                        ))
                    ),
                    "CovBootstrapCommandParam" => {
                        let pattern = &value("5").unwrap().as_list().unwrap()[2];
                        let fields = pattern.as_list().unwrap();
                        assert_eq!(fields[0], Brace::str("Pattern"));
                        assert_eq!(fields.len(), 2);
                        assert_eq!(value("6"), Some(&parsed("{\"N\",1}")));
                    }
                    "CovBootstrapCommandDisable" | "CovBootstrapCommandKeep" => {
                        assert_eq!(props.len(), 2)
                    }
                    _ => {}
                }
            }
            let builtin = owners.iter().find(|r| r.name == "CovTemplate").unwrap();
            let mut missing_group = input.clone();
            let descriptor =
                String::from_utf8(inflate(&missing_group.staged_rows[&builtin.uuid]).unwrap())
                    .unwrap();
            let changed = descriptor.replace(
                "aabb34e1-98c1-4bd0-bf7f-243f95437b44",
                "00000000-0000-0000-0000-000000abc987",
            );
            assert_ne!(descriptor, changed);
            missing_group
                .staged_rows
                .insert(builtin.uuid.clone(), deflate(changed.as_bytes()).unwrap());
            assert!(
                plan(&missing_group, &options).is_err(),
                "native refuses an unknown command group identity"
            );
        }
    }
}

#[test]
fn declared_common_command_module_does_not_change_service_caches() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let header_only = plan(&cohort(profile, Some(false)), &options).unwrap();
        let input = member_source_input(
            profile,
            false,
            Some(1),
            true,
            MemberSource {
                registry_cohort: Some(false),
                common_form: true,
                common_resources: Some(common_resources::Case::Mixed),
                command_group_cohort: Some(false),
                common_command_cohort: Some(false),
                command_module: true,
                ..Default::default()
            },
        );
        let with_module = plan(&input, &options).unwrap();
        for row in header_only
            .params
            .iter()
            .filter(|row| row.name.ends_with(".si"))
        {
            let other = with_module
                .params
                .iter()
                .find(|r| r.name == row.name)
                .unwrap();
            assert_eq!(inflate(&row.bytes).unwrap(), inflate(&other.bytes).unwrap());
        }
        assert_eq!(header_only.names, with_module.names);
        assert_eq!(header_only.schema.to_text(), with_module.schema.to_text());
        let name = with_module
            .asset_rows
            .iter()
            .find(|r| r.ends_with(".2") && !header_only.asset_rows.contains(r))
            .unwrap();
        assert!(input.staged_rows.contains_key(name));
        let mut invalid = input.clone();
        invalid
            .staged_rows
            .insert(name.clone(), deflate(b"{not-a-command-module}").unwrap());
        assert!(plan(&invalid, &options).is_err());
    }
}

#[test]
fn explicitly_opaque_command_parameter_uuid_is_preserved_as_native() {
    const OPAQUE: &str = "00000000-0000-0000-0000-000000abc987";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let mut input = cohort(profile, Some(false));
        let before = plan(&input, &options).unwrap();
        let cache = before
            .params
            .iter()
            .find(|row| row.name == rows::REGISTRY)
            .unwrap();
        let registry =
            ibcmd_restructure_engine::si::parse(&inflate(&cache.bytes).unwrap()).unwrap();
        let command = registry
            .records
            .iter()
            .find(|r| {
                r.name == "CovTemplate"
                    && kind_of_class(&registry.classes[r.kind]) == Some("CommonCommand")
            })
            .unwrap();
        let body = String::from_utf8(inflate(&input.staged_rows[&command.uuid]).unwrap()).unwrap();
        let marker = r#"{"Pattern"}"#;
        assert_eq!(body.matches(marker).count(), 1, "{body}");
        let changed = body.replace(marker, &format!(r##"{{"Pattern",{{"#",{OPAQUE}}}}}"##));
        input
            .staged_rows
            .insert(command.uuid.clone(), deflate(changed.as_bytes()).unwrap());
        let after = plan(&input, &options).unwrap();
        assert_eq!(after.names, before.names);
        assert_eq!(after.schema.to_text(), before.schema.to_text());
        let mut differences = Vec::new();
        for old in &before.params {
            if !old.name.ends_with(".si") {
                continue;
            }
            let new = after
                .params
                .iter()
                .find(|row| row.name == old.name)
                .unwrap();
            if inflate(&new.bytes).unwrap() != inflate(&old.bytes).unwrap() {
                differences.push(old.name.as_str());
                assert_eq!(
                    format!("{:x}", Sha256::digest(inflate(&new.bytes).unwrap())),
                    "0a6f27833aa321f98725adcef44c700aef9ed254b229c83701b991d4f3135df4"
                );
            }
        }
        assert_eq!(differences, [CACHE_E05C0074]);
        let malformed = changed.replace(OPAQUE, "not-a-uuid");
        input
            .staged_rows
            .insert(command.uuid.clone(), deflate(malformed.as_bytes()).unwrap());
        assert!(
            plan(&input, &options).is_err(),
            "a malformed wire type identity is not an opaque UUID"
        );
    }
}
