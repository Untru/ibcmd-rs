//! Actual navigation journal form descriptor and dynamic list body.
use super::*;
use ibcmd_restructure::service_cache::rows;

const KIND: &str = "DocumentJournal";
const FORM: &str = "DocumentJournals/CovNavigationJournal/Forms/ListForm";
#[derive(Clone, Copy)]
pub(super) struct Mode(pub &'static str);

impl Mode {
    pub(super) fn native(self) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529")
            .join(self.0)
            .join("native")
    }
    fn input(self) -> BootstrapInput {
        source_with_additions(
            BootstrapProfile::Platform85,
            false,
            None,
            false,
            None,
            SourceAdditions {
                journal_forms: Some(self),
                common_attributes: (self.0 == "combined")
                    .then_some(common_attribute_source::Mode::Automatic),
                ..Default::default()
            },
        )
        .0
    }
    pub(super) fn body(self, context: &DescriptorContext) -> Vec<u8> {
        let xml = std::fs::read(self.native().join(format!("{FORM}/Ext/Form.xml"))).unwrap();
        ibcmd_form_writer::pack_native_form_body_blob_through(
            &xml,
            None,
            Some(&context.source),
            None,
        )
        .unwrap()
        .blob
    }
}
pub(super) fn extend_source(
    _profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    for relative in [
        "Documents/CovRecorder",
        "DocumentJournals/CovNavigationJournal",
        FORM,
    ] {
        let path = format!("{relative}.xml");
        files.push((
            source.join(&path),
            Arc::new(std::fs::read(mode.native().join(path)).unwrap()),
        ));
    }
    *configuration=String::from_utf8(configuration.clone()).unwrap().replace("</ChildObjects>",
        "<Document>CovRecorder</Document><DocumentJournal>CovNavigationJournal</DocumentJournal></ChildObjects>").into_bytes();
}

#[test]
fn public_navigation_journal_owns_the_managed_list_and_its_bundle() {
    for mode in [Mode("corpus-navigation-commands"), Mode("combined")] {
        let input = mode.input();
        let journal = &descriptor_names(&input, KIND)[0];
        let form = "dfca4e7a-ba31-5c1a-9b4f-2b35b0c708c6";
        let key = format!("{form}.0");
        let result = plan(&input, &options()).unwrap();
        assert!(result.asset_rows.contains(&key));
        let bytes = &result
            .params
            .iter()
            .find(|r| r.name == rows::REGISTRY)
            .unwrap()
            .bytes;
        let registry = ibcmd_restructure_engine::si::parse(&inflate(bytes).unwrap()).unwrap();
        let item = registry.records.iter().find(|r| r.uuid == form).unwrap();
        assert_eq!(&item.parent, journal);
        assert_eq!(item.name, "ListForm");
        assert_eq!(
            registry.classes[item.kind],
            "ec81ad10-ca07-11d5-b9a5-0050bae0a95d"
        );
        for name in [form, key.as_str()] {
            let mut bad = mode.input();
            bad.staged_rows.remove(name).unwrap();
            regenerate_versions(&mut bad);
            assert!(plan(&bad, &options()).is_err());
        }
        let mut bad = mode.input();
        bad.staged_rows
            .insert(key.clone(), deflate(b"{0}").unwrap());
        regenerate_versions(&mut bad);
        assert!(plan(&bad, &options()).is_err());
        let mut bad = mode.input();
        let raw = String::from_utf8(inflate(&bad.staged_rows[journal]).unwrap()).unwrap();
        let changed = raw.replace(
            "ec81ad10-ca07-11d5-b9a5-0050bae0a95d",
            "238e7e88-3c5f-48b2-8a3b-81ebbecb20ed",
        );
        assert_ne!(changed, raw);
        bad.staged_rows
            .insert(journal.clone(), deflate(changed.as_bytes()).unwrap());
        regenerate_versions(&mut bad);
        assert!(plan(&bad, &options()).is_err());
    }
}
