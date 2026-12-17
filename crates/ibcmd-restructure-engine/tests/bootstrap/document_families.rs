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
    dimension_length: Option<u32>,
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
            BootstrapProfile::Platform854 => {
                unreachable!("fixture pair covers only 8.3.27 and 8.5.1")
            }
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
                if let Some(length) = self.dimension_length {
                    let child = if kind == "Document" {
                        owner_members::attribute_xml(
                            &Uuid::from_u128(0x921).to_string(),
                            "OwnText",
                            false,
                        )
                    } else {
                        format!(
                            r#"<Dimension uuid="{}"><Properties><Name>DimensionText</Name><Synonym/><Comment/>
<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>{length}</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>
<DocumentMap><xr:Item xsi:type="xr:MDObjectRef">Document.CovRecorder.Attribute.OwnText</xr:Item></DocumentMap>
<RegisterRecordsMap/></Properties></Dimension>"#,
                            Uuid::from_u128(0x922)
                        )
                    };
                    xml = xml.replace(
                        "<ChildObjects/>",
                        &format!("<ChildObjects>{child}</ChildObjects>"),
                    );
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
        dimension_length: None,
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

#[test]
fn sequences_publish_recorder_and_boundaries_and_verify_dimension_maps() {
    use ibcmd_restructure_engine::restructure::caches::{
        type_sets::{TypeSets, member_id},
        xdto_types::XdtoModel,
    };
    let case = Case {
        family: "Sequence",
        folder: "Sequences",
        omit_registration: false,
        dimension_length: None,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        for dimension_length in [None, Some(12)] {
            let input = Case {
                dimension_length,
                ..case
            }
            .input(profile);
            let result = plan(&input, &opts).unwrap();
            let owner = descriptor_names(&input, "Sequence").pop().unwrap();
            let recorder = descriptor_names(&input, "Document").pop().unwrap();
            check_relationship(&result, &owner, &recorder, &[0, 2, 1]);
            let seq = result.names.number_of(&owner, "Seq").unwrap();
            let boundary = result.names.number_of(&owner, "SeqB").unwrap();
            let main = result
                .created_tables
                .iter()
                .find(|t| t.name == format!("_Seq{seq}"))
                .unwrap();
            let b = result
                .created_tables
                .iter()
                .find(|t| t.name == format!("_SeqB{boundary}"))
                .unwrap();
            assert_eq!(main.indexes.len(), 2);
            assert_eq!(main.indexes[0].unique, dimension_length.is_none());
            assert!(main.indexes[1].unique);
            assert_eq!(b.indexes.len(), usize::from(dimension_length.is_some()));
            let index = TypeIndex::parse(&cache(&result, rows::TYPE_INDEX)).unwrap();
            let entry = index
                .sections
                .iter()
                .flat_map(|s| &s.entries)
                .find(|e| e.object == owner)
                .unwrap();
            let sets = TypeSets::parse(&cache(&result, rows::TYPE_SETS)).unwrap();
            assert!(sets.sets.iter().any(|(key, members)| {
                key == "90639d75-0c70-4dce-994e-17840d13a3e3"
                    && members
                        .iter()
                        .any(|item| member_id(item) == Some(entry.types[1].type_id.as_str()))
            }));
            let names = NamesTables::parse(&cache(&result, rows::NAMES_TABLES)).unwrap();
            let typed = names
                .entries
                .iter()
                .filter(|e| e.object == owner)
                .map(|e| e.table.as_ref().unwrap().number)
                .collect::<Vec<_>>();
            assert_eq!(typed, [seq, boundary]);
            let xdto = XdtoModel::parse(&cache(&result, rows::XDTO)).unwrap().xml;
            assert!(xdto.contains("SequenceRecord.CovTemplate"));
            assert!(xdto.contains("SequenceRecordSet.CovTemplate"));
            assert_eq!(
                xdto.contains("name=\"DimensionText\""),
                dimension_length.is_some()
            );
        }
        for (bad, expected) in [
            (
                Case {
                    omit_registration: true,
                    ..case
                },
                "Sequence requires at least one document",
            ),
            (
                Case {
                    dimension_length: Some(10),
                    ..case
                },
                "Sequence mapped attribute type differs",
            ),
        ] {
            let err = plan(&bad.input(profile), &opts).unwrap_err();
            assert!(format!("{err:#}").contains(expected), "{err:#}");
        }
    }
}

#[test]
fn filter_criteria_preserve_reference_patterns_and_virtual_names() {
    use ibcmd_metadata_model::metadata_model::export::object_names;
    use ibcmd_restructure::{brace::parse_row_strict, service_cache::CACHE_0B698DCD};
    let case = Case {
        family: "FilterCriterion",
        folder: "FilterCriteria",
        omit_registration: false,
        dimension_length: None,
    };
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let opts = BootstrapOptions {
            profile,
            ..options()
        };
        let input = case.input(profile);
        let result = plan(&input, &opts).unwrap();
        let ids = descriptor_names(&input, case.family);
        assert_eq!(ids.len(), 2);
        let doc = descriptor_names(&input, "Document").pop().unwrap();
        let desc = parse_row_strict(&inflate(&input.staged_rows[&doc]).unwrap()).unwrap();
        let reference = object_names("Document", &desc)
            .unwrap()
            .types
            .into_iter()
            .find(|t| t.category == "Ref")
            .unwrap();
        let filters = String::from_utf8(cache(&result, CACHE_0B698DCD)).unwrap();
        assert_eq!(filters.matches(&reference.type_id).count(), ids.len());
        let index = TypeIndex::parse(&cache(&result, rows::TYPE_INDEX)).unwrap();
        let names = NamesTables::parse(&cache(&result, rows::NAMES_TABLES)).unwrap();
        for owner in ids {
            let named = names.entries.iter().find(|e| e.object == owner).unwrap();
            assert!(named.table.is_none());
            assert!(named.name.starts_with("FilterCriterion."));
            let entry = index
                .sections
                .iter()
                .flat_map(|s| &s.entries)
                .find(|e| e.object == owner)
                .unwrap();
            assert_eq!(
                entry.types.iter().map(|s| s.index).collect::<Vec<_>>(),
                [0, 2]
            );
            assert!(filters.contains(&format!("{owner},0,0")));
        }
    }
}
