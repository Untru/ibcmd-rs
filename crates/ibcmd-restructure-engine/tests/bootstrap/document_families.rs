//! First application from the pinned standalone Coverage cohorts.
use super::*;
use ibcmd_metadata_model::metadata_model::xml::MetadataXml;
use ibcmd_restructure::service_cache::{CACHE_215D232C, CACHE_59274B8D, rows};
use ibcmd_restructure_engine::restructure::{
    bootstrap::BootstrapPlan,
    caches::{names_tables::NamesTables, type_index::TypeIndex},
};

#[derive(Clone, Copy)]
pub(super) struct Case {
    family: &'static str,
    folder: &'static str,
    omit_registration: bool,
}

impl Case {
    pub(super) fn extend_source(
        self,
        profile: BootstrapProfile,
        source: &std::path::Path,
        configuration: &mut Vec<u8>,
        files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    ) {
        let platform = match profile {
            BootstrapProfile::Platform83 => "8.3.27.2342",
            BootstrapProfile::Platform85 => "8.5.1.1150",
        };
        let tree = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/1c-fixtures/coverage")
            .join(platform)
            .join(self.folder.to_lowercase())
            .join("native");
        let config =
            MetadataXml::parse(&std::fs::read(tree.join("Configuration.xml")).unwrap()).unwrap();
        let objects = config.object().unwrap().child("ChildObjects").unwrap();
        let mut children = String::new();
        for (kind, folder) in [("Document", "Documents"), (self.family, self.folder)] {
            for owner in objects.children_named(kind) {
                let name = &owner.text;
                let path = format!("{folder}/{name}.xml");
                let mut xml = std::fs::read_to_string(tree.join(&path)).unwrap();
                if self.omit_registration && kind == self.family {
                    let changed = xml.replace(
                        r#"<xr:Item xsi:type="xr:MDObjectRef">Document.CovRecorder</xr:Item>"#,
                        "",
                    );
                    assert_ne!(xml, changed);
                    xml = changed;
                }
                files.push((source.join(path), Arc::new(xml.into_bytes())));
                children.push_str(&format!("<{kind}>{name}</{kind}>"));
            }
        }
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace("</ChildObjects>", &(children + "</ChildObjects>"))
            .into_bytes();
    }

    fn input(self, profile: BootstrapProfile) -> BootstrapInput {
        source_with_additions(
            profile,
            false,
            None,
            false,
            None,
            SourceAdditions {
                document_family: Some(self),
                ..Default::default()
            },
        )
        .0
    }
}

fn cache(result: &BootstrapPlan, key: &str) -> Vec<u8> {
    inflate(&result.params.iter().find(|r| r.name == key).unwrap().bytes).unwrap()
}

fn check_relationship(result: &BootstrapPlan, owner: &str, doc: &str, slots: &[u32]) {
    let index = TypeIndex::parse(&cache(result, rows::TYPE_INDEX)).unwrap();
    let entry = index
        .sections
        .iter()
        .flat_map(|s| &s.entries)
        .find(|e| e.object == owner)
        .unwrap();
    assert_eq!(
        entry
            .types
            .iter()
            .map(|slot| slot.index)
            .collect::<Vec<_>>(),
        slots
    );
    let links = String::from_utf8(cache(result, CACHE_59274B8D)).unwrap();
    assert!(links.contains(&format!("{{{owner},{doc}}}")), "{links}");
}

#[test]
fn document_journals_publish_measured_registration_and_reject_empty_documents() {
    let case = Case {
        family: "DocumentJournal",
        folder: "DocumentJournals",
        omit_registration: false,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = case.input(profile);
        let result = plan(&input, &opts).unwrap();
        let document = descriptor_names(&input, "Document").pop().unwrap();
        let owners = descriptor_names(&input, case.family);
        assert_eq!(owners.len(), 5);
        let names = NamesTables::parse(&cache(&result, rows::NAMES_TABLES)).unwrap();
        for id in owners {
            check_relationship(&result, &id, &document, &[0, 1, 2]);
            let n = result.names.number_of(&id, case.family).unwrap();
            let named = names.entries.iter().find(|r| r.object == id).unwrap();
            assert_eq!(named.table.as_ref().unwrap().number, n);
            let table = result
                .created_tables
                .iter()
                .find(|t| t.name == format!("_DocumentJournal{n}"))
                .unwrap();
            assert_eq!(table.indexes.len(), 2);
            assert!(table.indexes.iter().all(|idx| idx.unique));
            let fields = result
                .schema
                .named(&format!("DocumentJournal{n}"))
                .unwrap()
                .fields()
                .unwrap();
            assert_eq!(
                fields.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(),
                ["Document", "Date_Time", "Marked", "Posted", "Number"]
            );
        }
        assert_eq!(
            ibcmd_restructure::brace::parse_row_strict(&cache(&result, CACHE_215D232C)).unwrap(),
            ibcmd_restructure::brace::parse_row_strict(b"{0,{0}}").unwrap()
        );
        let bad = Case {
            omit_registration: true,
            ..case
        }
        .input(profile);
        let err = plan(&bad, &opts).unwrap_err();
        assert!(
            format!("{err:#}").contains("requires a registered document"),
            "{err:#}"
        );
    }
}
