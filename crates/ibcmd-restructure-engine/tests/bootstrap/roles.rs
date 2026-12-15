use super::*;
use ibcmd_restructure::service_cache::{DB_NAMES, rows};

pub(super) fn extend_roles(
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
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native"
    ));
    for name in ["CovTemplate", "CovObjectRights"] {
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<Role>{name}</Role></ChildObjects>"),
            )
            .into_bytes();
        let relative = format!("Roles/{name}.xml");
        files.push((
            source.join(&relative),
            Arc::new(std::fs::read(public.join(relative)).unwrap()),
        ));
    }
}

#[test]
fn first_apply_roles_preserve_bound_rights_and_only_change_registry() {
    check_role_targets(None);
}

#[test]
fn shared_processor_attributes_do_not_hide_unrelated_role_targets() {
    check_role_targets(Some("СвойПериод"));
}

fn check_role_targets(processor_pair: Option<&'static str>) {
    const ROLE: &str = "795a1a36-2756-58bb-92e0-03dd4fa34e13";
    const READ: &str = "1c87578f-9e09-4ec0-a991-5629c87b1588";
    const VIEW: &str = "aa6448f2-be0f-42ea-ba26-1af7f52b5b65";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = |roles| {
            source_with_additions(
                profile,
                false,
                Some(1),
                true,
                None,
                SourceAdditions {
                    roles,
                    processor_pair,
                    ..Default::default()
                },
            )
            .0
        };
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let control = plan(&source(false), &opts).unwrap();
        let mut input = source(true);
        let catalog = descriptor_names(&input, "Catalog").remove(0);
        let row = format!("{ROLE}.0");
        let empty = plan(&input, &opts).unwrap();
        let plain = format!(
            "{{10,{{1,{{{{1,{catalog},0,0}},{{0,{READ},1,{VIEW},1}}}}}},{{0}},4294967295,1,0,4294967295}}"
        );
        let bytes = deflate(plain.as_bytes()).unwrap();
        input.staged_rows.insert(row.clone(), bytes.clone());
        regenerate_versions(&mut input);
        let populated = plan(&input, &opts).unwrap();
        assert_eq!(input.staged_rows[&row], bytes);
        assert!(populated.asset_rows.contains(&row));
        assert!(!empty.asset_rows.contains(&row));
        assert_eq!(populated.schema.to_text(), control.schema.to_text());
        assert_eq!(populated.names.to_text(), control.names.to_text());
        assert_eq!(populated.created_tables, control.created_tables);
        assert_eq!(populated.initial_rows, control.initial_rows);
        let params = |p: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            p.params
                .iter()
                .filter(|r| r.name.ends_with(".si") || r.name.eq_ignore_ascii_case(DB_NAMES))
                .map(|r| (r.name.clone(), r.bytes.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(params(&populated), params(&empty));
        let mut populated_caches = params(&populated);
        let mut control_caches = params(&control);
        let registered = populated_caches.remove(rows::REGISTRY).unwrap();
        let original = control_caches.remove(rows::REGISTRY).unwrap();
        assert_ne!(registered, original);
        assert_eq!(populated_caches, control_caches);
        // Use the correct attribute flag so a bad flag cannot mask an
        // accidental first-wins lookup of the shared child UUID.
        let shared = Uuid::from_u128(nonpersistent::OWN_TEXT);
        let rights = plain.replace(&format!("{catalog},0,0}}"), &format!("{shared},0,1}}"));
        let mut ambiguous = input.clone();
        ambiguous
            .staged_rows
            .insert(row.clone(), deflate(rights.as_bytes()).unwrap());
        let failure = plan(&ambiguous, &opts).expect_err("ambiguous role target");
        assert!(
            format!("{failure:#}").contains("Role target is not a declared metadata identity"),
            "{failure:#}"
        );
        for bad in [
            plain.replace(&catalog, "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"),
            plain.replace(READ, "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa"),
            plain.replace(VIEW, READ),
            plain.replace(",0,0}", ",0,2}"),
        ] {
            assert_ne!(bad, plain);
            let mut invalid = input.clone();
            invalid
                .staged_rows
                .insert(row.clone(), deflate(bad.as_bytes()).unwrap());
            let failure = plan(&invalid, &opts).expect_err("invalid role");
            assert!(
                format!("{failure:#}").contains("initial Role rights body"),
                "{failure:#}"
            );
        }
    }
}
