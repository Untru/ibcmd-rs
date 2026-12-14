use super::*;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::{help_props::HelpProps, synonyms::Synonyms};

const ORDINARY_AND_MANAGED: &[&str] = &[
    "CovExplanation_Cov",
    "CovIncludeHelpInContents_true",
    "CovLayoutTemplate",
    "CovMobilePermissionMessages",
    "CovTemplate",
    "CovUseStandardCommands_false",
    "CovFormType_Managed",
];

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let public = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/CommonForms"
    ));
    for name in ORDINARY_AND_MANAGED {
        let file = format!("{name}.xml");
        let mut xml = std::fs::read_to_string(public.join(&file)).unwrap();
        if *name == "CovFormType_Managed" {
            xml = xml.replace("<ExtendedPresentation/>", "<ExtendedPresentation><v8:item><v8:lang>ru</v8:lang><v8:content>Managed caption</v8:content></v8:item></ExtendedPresentation>");
        }
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<CommonForm>{name}</CommonForm></ChildObjects>"),
            )
            .into_bytes();
        files.push((
            source.join("CommonForms").join(file),
            Arc::new(xml.into_bytes()),
        ));
    }
}

fn input(profile: BootstrapProfile, mixed: bool, descriptor_forms: bool) -> BootstrapInput {
    source_with_additions(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        None,
        SourceAdditions {
            common_form_descriptors: descriptor_forms,
            ..Default::default()
        },
    )
    .0
}

#[test]
fn native_bodyless_common_forms_publish_registry_and_presentation_caches() {
    use ibcmd_restructure::brace::Brace;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for mixed in [false, true] {
            let source = input(profile, mixed, true);
            let base = plan(&input(profile, mixed, false), &opts).unwrap();
            let actual =
                plan(&source, &opts).expect("native admits bodyless ordinary and managed forms");
            assert_eq!(actual.names.to_text(), base.names.to_text());
            assert_eq!(actual.schema.to_text(), base.schema.to_text());
            assert_eq!(actual.created_tables, base.created_tables);
            let registry = ibcmd_restructure_engine::si::parse(
                &inflate(
                    &actual
                        .params
                        .iter()
                        .find(|row| row.name == rows::REGISTRY)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            let help = HelpProps::parse(
                &inflate(
                    &actual
                        .params
                        .iter()
                        .find(|row| row.name == rows::HELP_PROPS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            let forms = descriptor_names(&source, "CommonForm");
            assert_eq!(forms.len(), 7);
            let mut explanation = None;
            let mut caption = None;
            for id in forms {
                assert!(!source.staged_rows.contains_key(&format!("{id}.0")));
                let record = registry.records.iter().find(|r| r.uuid == id).unwrap();
                let form_type = i64::from(record.name == "CovFormType_Managed");
                let prop = help.entries.iter().find(|r| r.key == id).unwrap();
                assert_eq!(
                    prop.props,
                    vec![(
                        "15".into(),
                        Brace::List(vec![Brace::str("N"), Brace::num(form_type)])
                    )]
                );
                if record.name == "CovExplanation_Cov" {
                    explanation = Some(id.clone());
                }
                if record.name == "CovFormType_Managed" {
                    caption = Some(id);
                }
            }
            let syn = Synonyms::parse(
                &inflate(
                    &actual
                        .params
                        .iter()
                        .find(|row| row.name == rows::SYNONYMS)
                        .unwrap()
                        .bytes,
                )
                .unwrap(),
            )
            .unwrap();
            assert!(syn.sections[0].entries.contains(&(
                caption.unwrap(),
                Synonyms::value(&[("ru".into(), "Managed caption".into())])
            )));
            assert!(syn.sections[7].entries.contains(&(
                explanation.unwrap(),
                Synonyms::value(&[("ru".into(), "Cov".into())])
            )));
        }
    }
}

#[test]
fn common_form_stored_names_round_trip_verbatim() {
    use ibcmd_restructure::service_cache::rows;
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let baseline = input(profile, false, true);
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let original = plan(&baseline, &opts).unwrap();
        let registry =
            |result: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
                inflate(
                    &result
                        .params
                        .iter()
                        .find(|row| row.name == rows::REGISTRY)
                        .unwrap()
                        .bytes,
                )
                .unwrap()
            };
        let old_registry = registry(&original);
        let parsed = ibcmd_restructure_engine::si::parse(&old_registry).unwrap();
        let entry = parsed
            .records
            .iter()
            .find(|x| x.name == "CovFormType_Managed")
            .unwrap();
        let source =
            String::from_utf8(inflate(&baseline.staged_rows[&entry.uuid]).unwrap()).unwrap();
        let marker = format!(r#""{}""#, entry.name);
        assert_eq!(source.matches(&marker).count(), 1);
        for invalid in [
            "..",
            ".",
            "NUL",
            "COM1",
            "bad:drive",
            "bad/name",
            r"bad\name",
            "bad.",
            "bad ",
        ] {
            let mut changed = baseline.clone();
            changed.staged_rows.insert(
                entry.uuid.clone(),
                deflate(
                    source
                        .replace(&marker, &format!(r#""{invalid}""#))
                        .as_bytes(),
                )
                .unwrap(),
            );
            assert!(plan(&changed, &opts).is_err(), "{invalid}");
        }
        for (prefix, suffix) in [
            ("", "_#162779"),
            ("#", ""),
            ("1", ""),
            ("", " WithSpace"),
            ("", ".Dot"),
            ("", "-Dash"),
        ] {
            let mut changed = baseline.clone();
            let mut expected = old_registry.clone();
            let name = format!("{prefix}{}{suffix}", entry.name);
            let replacement = format!("\"{name}\"");
            changed.staged_rows.insert(
                entry.uuid.clone(),
                deflate(source.replace(&marker, &replacement).as_bytes()).unwrap(),
            );
            let record = String::from_utf8(old_registry[entry.start..entry.end].to_vec()).unwrap();
            expected.splice(
                entry.start..entry.end,
                record.replacen(&marker, &replacement, 1).into_bytes(),
            );
            let result =
                plan(&changed, &opts).expect("native stored names need not be BSL identifiers");
            assert_eq!(registry(&result), expected);
            assert_eq!(result.schema.to_text(), original.schema.to_text());
            assert_eq!(result.names.to_text(), original.names.to_text());
            for row in result
                .params
                .iter()
                .filter(|r| r.name.ends_with(".si") && r.name != rows::REGISTRY)
            {
                let old = original
                    .params
                    .iter()
                    .find(|other| other.name == row.name)
                    .unwrap();
                assert_eq!(inflate(&row.bytes).unwrap(), inflate(&old.bytes).unwrap());
            }
        }
    }
}
