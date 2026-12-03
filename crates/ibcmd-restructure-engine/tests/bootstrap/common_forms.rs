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
    member_source_input(
        profile,
        false,
        mixed.then_some(1),
        mixed,
        MemberSource {
            common_form_descriptors: descriptor_forms,
            own_attributes: mixed,
            ..Default::default()
        },
    )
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
fn present_common_form_bodies_and_descriptor_envelopes_are_not_guessed() {
    use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let source = input(profile, false, true);
        let ids = descriptor_names(&source, "CommonForm");
        let owner = |name: &str| {
            ids.iter()
                .find(|id| {
                    String::from_utf8_lossy(&inflate(&source.staged_rows[*id]).unwrap())
                        .contains(&format!("\"{name}\""))
                })
                .unwrap()
                .clone()
        };
        let ordinary = owner("CovTemplate");
        let managed = owner("CovFormType_Managed");
        for (id, expected) in [
            (&ordinary, "ordinary CommonForm body validation"),
            (&managed, "invalid form bundle"),
        ] {
            let mut invalid = source.clone();
            invalid
                .staged_rows
                .insert(format!("{id}.0"), deflate(b"not a form bundle").unwrap());
            regenerate_versions(&mut invalid);
            let error = plan(&invalid, &opts).unwrap_err();
            assert!(format!("{error:#}").contains(expected), "{error:#}");
        }
        let mut invalid = source.clone();
        let mut tree =
            parse_row_strict(&inflate(&invalid.staged_rows[&ordinary]).unwrap()).unwrap();
        let Brace::List(fields) = &mut tree else {
            panic!("metadata descriptor is not a list")
        };
        fields.push(Brace::num(123));
        invalid
            .staged_rows
            .insert(ordinary, deflate(&serialize_row(&tree)).unwrap());
        assert!(plan(&invalid, &opts).is_err());
    }
}
