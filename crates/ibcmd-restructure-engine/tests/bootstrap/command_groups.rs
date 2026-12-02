use super::*;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
use ibcmd_restructure::service_cache::{CACHE_E05C0074, rows};
use ibcmd_restructure_engine::restructure::caches::help_props::HelpProps;

const CODE_PICTURE: &str = "f339cd2d-7d1f-5b01-9cb0-1f63a0fb8999";
const COMMON_PICTURE: &str = "6a75a6f6-c82f-55e4-98e3-3d6ee343cf24";

fn append(configuration: &mut Vec<u8>, name: &str) {
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace(
            "</ChildObjects>",
            &format!("<CommandGroup>{name}</CommandGroup></ChildObjects>"),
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
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/CommandGroups"
    ));
    let mut entries = std::fs::read_dir(&public)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
        .collect::<Vec<_>>();
    entries.sort();
    assert_eq!(entries.len(), 6);
    for path in entries {
        append(configuration, path.file_stem().unwrap().to_str().unwrap());
        files.push((
            source.join("CommandGroups").join(path.file_name().unwrap()),
            Arc::new(std::fs::read(path).unwrap()),
        ));
    }
    if !properties {
        return;
    }
    let template = std::fs::read_to_string(public.join("CovTemplate.xml")).unwrap();
    let parsed = MetadataXml::parse(template.as_bytes()).unwrap();
    let original = parsed.object().unwrap().attr("uuid").unwrap();
    for (name, identity, representation, category, picture, tooltip) in [
        (
            "CovBootstrapGroupCodePicture",
            CODE_PICTURE,
            "Text",
            "FormNavigationPanel",
            "<Picture><xr:Ref>StdPicture.Print</xr:Ref><xr:LoadTransparent>false</xr:LoadTransparent></Picture>",
            "<ToolTip><v8:item><v8:lang>ru</v8:lang><v8:content>Стандартная картинка</v8:content></v8:item><v8:item><v8:lang>en</v8:lang><v8:content>Standard picture</v8:content></v8:item></ToolTip>",
        ),
        (
            "CovBootstrapGroupCommonPicture",
            COMMON_PICTURE,
            "PictureAndText",
            "ActionsPanel",
            "<Picture><xr:Ref>CommonPicture.ResourcePicture</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent></Picture>",
            "<ToolTip/>",
        ),
    ] {
        let xml = template
            .replace(original, identity)
            .replace("<Name>CovTemplate</Name>", &format!("<Name>{name}</Name>"))
            .replace(
                "<Representation>Auto</Representation>",
                &format!("<Representation>{representation}</Representation>"),
            )
            .replace(
                "<Category>NavigationPanel</Category>",
                &format!("<Category>{category}</Category>"),
            )
            .replace("<Picture/>", picture)
            .replace("<ToolTip/>", tooltip);
        append(configuration, name);
        files.push((
            source.join("CommandGroups").join(format!("{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
}

fn cohort(profile: BootstrapProfile, groups: Option<bool>) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            registry_cohort: Some(false),
            common_form: true,
            common_resources: Some(common_resources::Case::Mixed),
            command_group_cohort: groups,
            ..Default::default()
        },
    )
}

#[test]
fn measured_command_group_cache_and_help_properties_match_native() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        let before = plan(&cohort(profile, None), &options).unwrap();
        for (extra, expected_count, native_cache_sha) in [
            (
                false,
                6,
                "af44cd373b60b6bc846a77ed90ed97d03e60acaf3a4aed81d6af576d5582b571",
            ),
            (
                true,
                8,
                "0f70788dd449fc7675bff56a08c9593d6005e016391d7ea7c28dad5c066d86d0",
            ),
        ] {
            let input = cohort(profile, Some(extra));
            let candidate = plan(&input, &options)
                .unwrap_or_else(|err| panic!("{profile:?}, {extra}: {err:#}"));
            assert_eq!(candidate.schema.to_text(), before.schema.to_text());
            assert_eq!(candidate.names, before.names);
            assert_eq!(candidate.created_tables, before.created_tables);
            assert_eq!(candidate.initial_rows, before.initial_rows);
            let service = |plan: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| -> BTreeMap<String, Vec<u8>> {
                plan.params.iter().filter(|r| r.name.ends_with(".si")).map(|r| (r.name.clone(), inflate(&r.bytes).unwrap())).collect()
            };
            let old = service(&before);
            let new = service(&candidate);
            assert_eq!(new.len(), 16);
            assert_eq!(
                format!("{:x}", Sha256::digest(&new[CACHE_E05C0074])),
                native_cache_sha
            );
            let changed = new
                .iter()
                .filter(|(k, v)| old[*k] != **v)
                .map(|(k, _)| k.as_str())
                .collect::<Vec<_>>();
            assert_eq!(changed, [rows::REGISTRY, rows::HELP_PROPS, CACHE_E05C0074]);
            let registry = ibcmd_restructure_engine::si::parse(&new[rows::REGISTRY]).unwrap();
            let groups = registry
                .records
                .iter()
                .filter(|r| registry.classes[r.kind] == "1c57eabe-7349-44b3-b1de-ebfeab67b47d")
                .collect::<Vec<_>>();
            assert_eq!(groups.len(), expected_count);
            let help = HelpProps::parse(&new[rows::HELP_PROPS]).unwrap();
            let old_help = HelpProps::parse(&old[rows::HELP_PROPS]).unwrap();
            assert_eq!(help.entries.len(), old_help.entries.len() + expected_count);
            for item in &old_help.entries {
                assert!(help.entries.contains(item));
            }
            // The independent mixed native controls establish this explicit
            // insertion walk (which differs from registry/root class order).
            use ibcmd_restructure_engine::restructure::caches::{
                order::iteration_order, root::kind_of_class,
            };
            let mut visit = Vec::new();
            for family in [
                &["Catalog", "Document", "Enum"][..],
                &["CommonForm"][..],
                &["CommandGroup"][..],
                &["Form"][..],
            ] {
                visit.extend(
                    registry
                        .records
                        .iter()
                        .filter(|record| {
                            kind_of_class(&registry.classes[record.kind])
                                .is_some_and(|kind| family.contains(&kind))
                                && help.entries.iter().any(|entry| entry.key == record.uuid)
                        })
                        .map(|record| record.uuid.as_str()),
                );
            }
            visit.push(ibcmd_restructure::brace::NIL_UUID);
            assert_eq!(visit.len(), help.entries.len());
            assert_eq!(
                help.entries
                    .iter()
                    .map(|entry| entry.key.as_str())
                    .collect::<Vec<_>>(),
                iteration_order(visit).unwrap(),
                "{profile:?}: native group help insertion order"
            );
            for owner in &groups {
                let props = &help
                    .entries
                    .iter()
                    .find(|v| v.key == owner.uuid)
                    .unwrap()
                    .props;
                assert_eq!(
                    props.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
                    ["13", "14", "17"]
                );
                if owner.uuid == CODE_PICTURE || owner.uuid == COMMON_PICTURE {
                    let expected_picture = if owner.uuid == CODE_PICTURE {
                        "{4,1,{-13},\"\",-1,-1,0,0,\"\"}"
                    } else {
                        "{4,1,{0,00000000-0000-0000-0000-000000000100},\"\",-1,-1,1,0,\"\"}"
                    };
                    assert_eq!(
                        props[1].1.as_list().unwrap()[2],
                        parse_row_strict(expected_picture.as_bytes()).unwrap()
                    );
                }
            }
            let mut invalid = input.clone();
            let owner = &groups[0].uuid;
            let mut tree =
                parse_row_strict(&inflate(&invalid.staged_rows[owner]).unwrap()).unwrap();
            let Brace::List(items) = &mut tree else {
                panic!("descriptor tuple")
            };
            items.push(Brace::num(123));
            invalid
                .staged_rows
                .insert(owner.clone(), deflate(&serialize_row(&tree)).unwrap());
            assert!(plan(&invalid, &options).is_err());
            if extra {
                let mut unknown_picture = input.clone();
                let original = String::from_utf8(
                    inflate(&unknown_picture.staged_rows[COMMON_PICTURE]).unwrap(),
                )
                .unwrap();
                let unresolved = original.replace(
                    "00000000-0000-0000-0000-000000000100",
                    "00000000-0000-0000-0000-000000abc123",
                );
                assert_ne!(original, unresolved);
                unknown_picture.staged_rows.insert(
                    COMMON_PICTURE.to_owned(),
                    deflate(unresolved.as_bytes()).unwrap(),
                );
                // Independent native opaque-picture controls explicitly
                // preserve the stored missing-picture UUID in HelpProps.
                let opaque = plan(&unknown_picture, &options).unwrap();
                let changed = service(&opaque);
                for (name, expected) in &new {
                    if name != rows::HELP_PROPS {
                        assert_eq!(&changed[name], expected);
                    }
                }
                let help = HelpProps::parse(&changed[rows::HELP_PROPS]).unwrap();
                let entry = help
                    .entries
                    .iter()
                    .find(|entry| entry.key == COMMON_PICTURE)
                    .unwrap();
                assert_eq!(
                    entry.props[1].1.as_list().unwrap()[2],
                    parse_row_strict(
                        b"{4,1,{0,00000000-0000-0000-0000-000000abc123},\"\",-1,-1,1,0,\"\"}"
                    )
                    .unwrap()
                );
            }
        }
    }
}
