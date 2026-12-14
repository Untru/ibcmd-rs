use super::*;
use ibcmd_restructure::service_cache::{DB_NAMES, rows};

fn append(configuration: &mut Vec<u8>, kind: &str, name: &str) {
    *configuration = String::from_utf8(configuration.clone())
        .unwrap()
        .replace(
            "</ChildObjects>",
            &format!("<{kind}>{name}</{kind}></ChildObjects>"),
        )
        .into_bytes();
}

pub(super) fn extend_styles(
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
    for (folder, kind, name) in [
        ("Styles", "Style", "CovTemplate"),
        ("Styles", "Style", "CovErpParityStyle"),
        ("StyleItems", "StyleItem", "CovStyleColorTomato"),
    ] {
        append(configuration, kind, name);
        let relative = format!("{folder}/{name}.xml");
        files.push((
            source.join(&relative),
            Arc::new(std::fs::read(public.join(relative)).unwrap()),
        ));
    }
}

#[test]
fn first_apply_style_bodies_are_typed_and_have_no_additional_service_cache() {
    const STYLE: &str = "c5303380-eb13-5fd9-9c2d-021e4d6c7df9";
    const ITEM: &str = "b511cb06-1e6a-5e97-8da3-b7cff16140e5";
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let source = |styles| {
            source_with_additions(
                profile,
                false,
                Some(1),
                true,
                None,
                SourceAdditions {
                    styles,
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
        // Actual reference shapes: native 27/85 direct, web & standard/custom
        // references, font mask 62, border and a custom key, plus 85 brand.
        let plain = if profile == BootstrapProfile::Platform83 {
            format!(
                "{{1,6,{{{{-1}},0,{{3,2,{{119}}}}}},{{{{-3}},0,{{3,3,{{0,{ITEM}}}}}}},{{{{-7}},0,{{3,3,{{-1}}}}}},{{{{-20}},1,{{7,2,62,{{-31}},120,700,1,0,1,1,100}}}},{{{{-18}},2,{{3,1,{{-18}},0,0,0}}}},{{{{0,{ITEM}}},0,{{3,0,{{5649426}}}}}}}}"
            )
        } else {
            format!(
                "{{2,6,{{{{-1}},0,{{4,2,{{119}},2}}}},{{{{-3}},0,{{4,3,{{0,{ITEM}}},3}}}},{{{{-7}},0,{{4,3,{{-1}},3}}}},{{{{-20}},1,{{8,2,62,{{-31}},120,700,1,0,1,1,100}}}},{{{{-18}},2,{{3,1,{{-18}},0,0,0}}}},{{{{0,{ITEM}}},0,{{4,0,{{5649426}},0}}}},{{1,{{0,{{4,0,{{3412651}},0}}}}}}}}"
            )
        };
        let row = format!("{STYLE}.0");
        let empty = plan(&input, &opts).unwrap();
        input
            .staged_rows
            .insert(row.clone(), deflate(plain.as_bytes()).unwrap());
        regenerate_versions(&mut input);
        let populated = plan(&input, &opts).unwrap();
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
        populated_caches.remove(rows::REGISTRY);
        control_caches.remove(rows::REGISTRY);
        assert_eq!(populated_caches, control_caches);
        let registry = populated
            .params
            .iter()
            .find(|r| r.name == rows::REGISTRY)
            .unwrap();
        let registry =
            ibcmd_restructure_engine::si::parse(&inflate(&registry.bytes).unwrap()).unwrap();
        assert!(
            registry
                .records
                .iter()
                .any(|r| r.uuid == STYLE && r.name == "CovErpParityStyle")
        );
        for bad in [
            plain.replace("119", "999999"),
            plain.replace(ITEM, STYLE),
            plain.replace("{-31}", "{-1}"),
            plain.replace("120,700", "120,weight"),
            plain.replace("1,0,1,1,100", "1,2,1,1,100"),
            plain.replace("},0,{", "},2,{"),
        ] {
            assert_ne!(bad, plain);
            let mut invalid = input.clone();
            invalid
                .staged_rows
                .insert(row.clone(), deflate(bad.as_bytes()).unwrap());
            regenerate_versions(&mut invalid);
            assert!(plan(&invalid, &opts).is_err(), "accepted {bad}");
        }
        let mut wrong_suffix = input.clone();
        wrong_suffix
            .staged_rows
            .insert(format!("{STYLE}.1"), deflate(b"{0}").unwrap());
        regenerate_versions(&mut wrong_suffix);
        assert!(plan(&wrong_suffix, &opts).is_err());
    }
}
