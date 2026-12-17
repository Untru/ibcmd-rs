use super::*;
use ibcmd_restructure::service_cache::{DB_NAMES, rows};

fn fixture(profile: BootstrapProfile) -> PathBuf {
    let version = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2342",
        BootstrapProfile::Platform85 => "8.5.1.1150",
        BootstrapProfile::Platform854 => unreachable!("fixture pair covers only 8.3.27 and 8.5.1"),
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{version}/eventsubscriptions/native"
    ))
}

fn handler(profile: BootstrapProfile) -> Vec<u8> {
    std::fs::read(fixture(profile).join("CommonModules/CovHandlers/Ext/Module.bsl")).unwrap()
}

pub(super) fn append(
    profile: BootstrapProfile,
    source: &std::path::Path,
    (sources, example): (&str, &str),
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
) {
    let path = format!("EventSubscriptions/{example}.xml");
    let types = sources
        .split(',')
        .map(|name| format!("<v8:Type>cfg:{name}</v8:Type>"))
        .collect::<String>();
    let xml = std::fs::read_to_string(fixture(profile).join(&path))
        .unwrap()
        .replace("<v8:Type>cfg:DocumentObject.CovRecorder</v8:Type>", &types)
        .replace(
            "CommonModule.CovHandlers.",
            "CommonModule.ФайловаяБазаПроверка.",
        );
    assert!(xml.contains(&types));
    files.push((source.join(path), Arc::new(xml.into_bytes())));
    *configuration = String::from_utf8(std::mem::take(configuration))
        .unwrap()
        .replace(
            "</ChildObjects>",
            &format!("<EventSubscription>{example}</EventSubscription></ChildObjects>"),
        )
        .into_bytes();
}

fn source(profile: BootstrapProfile, sources: Option<&'static str>) -> BootstrapInput {
    example(profile, sources.map(|types| (types, "CovTemplate")))
}

fn example(
    profile: BootstrapProfile,
    subscription: Option<(&'static str, &'static str)>,
) -> BootstrapInput {
    let mut input = source_with_additions(
        profile,
        false,
        Some(2),
        true,
        None,
        SourceAdditions {
            subscription,
            information_registers: Some(information_register_source::Case::Plain),
            ..Default::default()
        },
    )
    .0;
    // Use exactly the same common module in the matched control.
    {
        let owner = descriptor_names(&input, "CommonModule").remove(0);
        let module =
            ibcmd_module_blob::pack_module_blob_bytes_base_free(&handler(profile), None).unwrap();
        *input.staged_rows.get_mut(&format!("{owner}.0")).unwrap() = module.blob;
    }
    input
}

#[test]
fn subscriptions_only_add_one_registry_record() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let control = plan(&source(profile, None), &opts).unwrap();
        let params = |p: &ibcmd_restructure_engine::restructure::bootstrap::BootstrapPlan| {
            p.params
                .iter()
                .filter(|r| r.name.ends_with(".si") || r.name.eq_ignore_ascii_case(DB_NAMES))
                .map(|r| (r.name.clone(), r.bytes.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        let mut before = params(&control);
        let original = before.remove(rows::REGISTRY).unwrap();
        let original = inflate(&original).unwrap();
        let doc = "DocumentObject.CovTemplate";
        for (sources, name) in [
            (doc, "CovTemplate"),
            (doc, "CovEvent_BeforeDelete"),
            (doc, "CovEvent_FillCheckProcessing"),
            (doc, "CovEvent_Filling"),
            (doc, "CovEvent_OnCopy"),
            (doc, "CovEvent_OnSetNewNumber"),
            (doc, "CovEvent_OnWrite"),
            (doc, "CovEvent_Posting"),
            (
                "CatalogObject.CovTemplate,CatalogObject.CovUseStandardCommands_false",
                "CovTemplate",
            ),
            ("InformationRegisterRecordSet.CovTemplate", "CovTemplate"),
        ] {
            let input = example(profile, Some((sources, name)));
            let id = descriptor_names(&input, "EventSubscription").remove(0);
            let output = plan(&input, &opts).unwrap();
            assert_eq!(output.schema.to_text(), control.schema.to_text());
            assert_eq!(output.names.to_text(), control.names.to_text());
            assert_eq!(output.created_tables, control.created_tables);
            assert_eq!(output.initial_rows, control.initial_rows);
            assert_eq!(output.files, control.files);
            assert_eq!(output.asset_rows, control.asset_rows);
            assert_eq!(
                output.preserved_platform_state,
                control.preserved_platform_state
            );
            let mut after = params(&output);
            let registered = after.remove(rows::REGISTRY).unwrap();
            assert_eq!(after, before);
            assert_registry_change(&input, &original, &inflate(&registered).unwrap(), &id, name);
        }
    }
}

#[test]
fn refuse_bad_event_owner_method_source_and_auxiliary_rows() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = source(profile, Some("CatalogObject.CovTemplate"));
        let id = descriptor_names(&input, "EventSubscription").remove(0);
        let module = descriptor_names(&input, "CommonModule").remove(0);
        let catalog = descriptor_names(&input, "Catalog").remove(0);
        let plain = String::from_utf8(inflate(&input.staged_rows[&id]).unwrap()).unwrap();
        // The source compiler coalesces identical XML types. Inject the
        // duplicate into the stored descriptor to test the actual planner.
        let pattern = plain.split_once(r#""Pattern","#).unwrap().1.trim_start();
        let item = &pattern[..=pattern.find('}').unwrap()];
        assert!(item.starts_with('{'));
        for bad in [
            plain.replace(item, &format!("{item},{item}")),
            plain.replace(&module, &catalog),
            plain.replace("CovSubscription", "1Invalid"),
            plain.replace("CovSubscription", "Invalid.Method"),
            plain.replace("BeforeWrite_ПередЗаписью", "Posting_ОбработкаПроведения"),
            plain.replace("BeforeWrite_ПередЗаписью", "BeforeWrite_ПриЗаписи"),
        ] {
            assert_ne!(plain, bad);
            let mut invalid = input.clone();
            invalid
                .staged_rows
                .insert(id.clone(), deflate(bad.as_bytes()).unwrap());
            plan(&invalid, &opts).expect_err("invalid subscription accepted");
        }
        let mut extra = input.clone();
        let key = format!("{module}.0");
        let body = extra.staged_rows[&key].clone();
        extra.staged_rows.insert(format!("{id}.0"), body);
        regenerate_versions(&mut extra);
        plan(&extra, &opts).expect_err("extra subscription asset");
        let mut missing = input;
        missing.staged_rows.remove(&key).unwrap();
        regenerate_versions(&mut missing);
        plan(&missing, &opts).expect_err("missing handler module");
        let mixed = source(
            profile,
            Some("CatalogObject.CovTemplate,DocumentObject.CovTemplate"),
        );
        plan(&mixed, &opts).expect_err("mixed source families");
        let reference = source(profile, Some("CatalogRef.CovTemplate"));
        plan(&reference, &opts).expect_err("reference instead of object source");
    }
}

// Resolve each class index against its own registry. A new first use can
// move class numbers without changing any peer record's logical contents.
fn registry_records(data: &[u8]) -> Vec<String> {
    let registry = ibcmd_restructure_engine::si::parse(data).unwrap();
    registry
        .records
        .iter()
        .map(|record| {
            let raw = std::str::from_utf8(&data[record.start..record.end]).unwrap();
            let prefix = format!("{},{},{},", record.uuid, record.parent, record.kind);
            let body = raw.strip_prefix(&prefix).unwrap();
            format!(
                "{},{},{},{body}",
                record.uuid, record.parent, registry.classes[record.kind]
            )
        })
        .collect()
}

fn assert_registry_change(
    input: &BootstrapInput,
    original: &[u8],
    added: &[u8],
    id: &str,
    name: &str,
) {
    use ibcmd_restructure_engine::restructure::{
        caches::root::{collections, kind_of_class},
        plan::configuration_uuid,
    };
    let parent = configuration_uuid(&input.staged_rows["root"]).unwrap();
    let root = ibcmd_metadata_model::metadata_model::brace::parse_row_strict(
        &inflate(&input.staged_rows[&parent]).unwrap(),
    )
    .unwrap();
    let class = collections(&root)
        .into_iter()
        .find(|c| kind_of_class(&c.class) == Some("EventSubscription"))
        .unwrap()
        .class;
    let mut actual = registry_records(added);
    let pos = actual.iter().position(|r| r.starts_with(id)).unwrap();
    assert_eq!(
        actual.remove(pos),
        format!("{id},{parent},{class},\"{name}\",\r\n{{1,0}},0,0")
    );
    assert_eq!(actual, registry_records(original));
    let mut classes = ibcmd_restructure_engine::si::parse(added).unwrap().classes;
    let index = classes.iter().position(|c| c == &class).unwrap();
    classes.remove(index);
    assert_eq!(
        classes,
        ibcmd_restructure_engine::si::parse(original)
            .unwrap()
            .classes
    );
}
