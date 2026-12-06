use super::*;
use ibcmd_restructure::service_cache::rows;
use ibcmd_restructure_engine::restructure::caches::{
    names_tables::NamesTables, type_index::TypeIndex, type_sets::TypeSets, xdto_types::XdtoModel,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    Multiple,
    Reverse,
    Dimension,
    TwoDimensions,
    Pair,
    Shared,
    Defined,
    Mismatch,
    Unlimited,
    SharedUnlimited,
    ForeignMapping,
    DuplicateMapping,
    Empty,
}

pub(super) fn extend_source(
    profile: BootstrapProfile,
    source: &std::path::Path,
    configuration: &mut Vec<u8>,
    files: &mut Vec<(PathBuf, Arc<Vec<u8>>)>,
    mode: Mode,
) {
    let platform = match profile {
        BootstrapProfile::Platform83 => "8.3.27.2214",
        BootstrapProfile::Platform85 => "8.5.1.1529",
    };
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../tests/fixtures/1c-fixtures/coverage/{platform}/combined/native/Sequences/CovTemplate.xml"
    ));
    let original = std::fs::read_to_string(&fixture).unwrap();
    let count = if mode == Mode::Pair { 2 } else { 1 };
    let reference = |name: &str| format!("<xr:Item xsi:type=\"xr:MDObjectRef\">{name}</xr:Item>");
    for i in 0..count {
        let name = if i == 0 {
            "CovTemplate"
        } else {
            "CovSequenceSecond"
        };
        let mut xml = original.clone();
        if i == 1 {
            for (index, old) in ibcmd_1c_text::uuid_like_values(&original)
                .into_iter()
                .enumerate()
            {
                xml = xml.replace(
                    &old,
                    &Uuid::from_u128(0x92_0000 + index as u128).to_string(),
                );
            }
            xml = xml.replace("CovTemplate", name);
        }
        if mode == Mode::Multiple || i == 1 {
            xml = xml.replace(
                "</Documents>",
                &format!("{}</Documents>", reference("Document.CovTemplate")),
            );
        } else if mode == Mode::Reverse {
            xml = xml.replace(
                "<Documents>",
                &format!("<Documents>{}", reference("Document.CovTemplate")),
            );
        } else if mode == Mode::Empty {
            xml = xml.replace(&reference("Document.CovRecorder"), "");
        }
        if matches!(
            mode,
            Mode::Dimension
                | Mode::TwoDimensions
                | Mode::Defined
                | Mode::Mismatch
                | Mode::Unlimited
                | Mode::ForeignMapping
                | Mode::DuplicateMapping
        ) {
            if mode != Mode::ForeignMapping {
                xml = xml.replace("Document.CovRecorder", "Document.CovTemplate");
            }
            let dimension = |index: u128, name: &str| {
                format!(
                    "<Dimension uuid=\"{}\"><Properties><Name>{name}</Name><Synonym/><Comment/><Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type><DocumentMap>{}</DocumentMap><RegisterRecordsMap/></Properties></Dimension>",
                    Uuid::from_u128(0x92_0100 + index),
                    reference("Document.CovTemplate.Attribute.OwnText")
                )
            };
            let mut children = dimension(0, "CovSequenceDimension");
            if mode == Mode::DuplicateMapping {
                children = children.replace(
                    "</DocumentMap>",
                    &format!(
                        "{}</DocumentMap>",
                        reference("Document.CovTemplate.Attribute.OwnText")
                    ),
                );
            }
            if mode == Mode::Mismatch {
                children =
                    children.replace("<v8:Length>12</v8:Length>", "<v8:Length>10</v8:Length>");
            }
            if mode == Mode::Unlimited {
                children = children
                    .replace("<v8:Length>12</v8:Length>", "<v8:Length>0</v8:Length>")
                    .replace(&reference("Document.CovTemplate.Attribute.OwnText"), "");
            }
            if mode == Mode::Defined {
                children = children.replace("<Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>12</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>", "<Type><v8:TypeSet>cfg:DefinedType.CovResourceType</v8:TypeSet></Type>");
                let alias = std::fs::read_to_string(
                    fixture
                        .parent()
                        .unwrap()
                        .parent()
                        .unwrap()
                        .join("DefinedTypes/CovResourceType.xml"),
                )
                .unwrap()
                .replace("<v8:Length>10</v8:Length>", "<v8:Length>12</v8:Length>");
                files.push((
                    source.join("DefinedTypes/CovResourceType.xml"),
                    Arc::new(alias.into_bytes()),
                ));
                *configuration = String::from_utf8(configuration.clone())
                    .unwrap()
                    .replace(
                        "</ChildObjects>",
                        "<DefinedType>CovResourceType</DefinedType></ChildObjects>",
                    )
                    .into_bytes();
            }
            if mode == Mode::TwoDimensions {
                children.push_str(&dimension(1, "CovSequenceSecondDimension"));
            }
            xml = xml.replace(
                "<ChildObjects/>",
                &format!("<ChildObjects>{children}</ChildObjects>"),
            );
        }
        *configuration = String::from_utf8(configuration.clone())
            .unwrap()
            .replace(
                "</ChildObjects>",
                &format!("<Sequence>{name}</Sequence></ChildObjects>"),
            )
            .into_bytes();
        files.push((
            source.join("Sequences").join(format!("{name}.xml")),
            Arc::new(xml.into_bytes()),
        ));
    }
}

fn input(profile: BootstrapProfile, mode: Mode) -> BootstrapInput {
    member_source_input(
        profile,
        false,
        Some(1),
        true,
        MemberSource {
            own_attributes: true,
            registry_cohort: Some(false),
            common_attributes: match mode {
                Mode::Shared => Some(common_attributes::Mode::Indexed),
                Mode::SharedUnlimited => Some(common_attributes::Mode::SequenceUnlimitedIndex),
                _ => None,
            },
            sequences: Some(mode),
            ..Default::default()
        },
    )
}

#[test]
fn sequence_first_publication_matches_recorder_and_boundary_relations() {
    let mut refused = Vec::new();
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        for mode in [
            Mode::Plain,
            Mode::Multiple,
            Mode::Reverse,
            Mode::Dimension,
            Mode::TwoDimensions,
            Mode::Pair,
            Mode::Shared,
            Mode::Defined,
        ] {
            let input = input(profile, mode);
            let opts = BootstrapOptions {
                profile,
                ..options()
            };
            let plan = match plan(&input, &opts) {
                Ok(p) => p,
                Err(e) => {
                    refused.push(format!("{profile:?}/{mode:?}: {e:#}"));
                    continue;
                }
            };
            let owners = descriptor_names(&input, "Sequence");
            assert_eq!(owners.len(), if mode == Mode::Pair { 2 } else { 1 });
            let cache = |name: &str| {
                inflate(
                    &plan
                        .params
                        .iter()
                        .find(|row| row.name == name)
                        .unwrap()
                        .bytes,
                )
                .unwrap()
            };
            let registry = ibcmd_restructure_engine::si::parse(&cache(rows::REGISTRY)).unwrap();
            let names = NamesTables::parse(&cache(rows::NAMES_TABLES)).unwrap();
            let index = TypeIndex::parse(&cache(rows::TYPE_INDEX)).unwrap();
            let sets = TypeSets::parse(&cache(rows::TYPE_SETS)).unwrap();
            let xdto = XdtoModel::parse(&cache(rows::XDTO)).unwrap();
            for owner in owners {
                let seq = plan.names.number_of(&owner, "Seq").unwrap();
                let boundary = plan.names.number_of(&owner, "SeqB").unwrap();
                let main_name = format!("_Seq{seq}");
                let boundary_name = format!("_SeqB{boundary}");
                let main = plan
                    .created_tables
                    .iter()
                    .find(|t| t.name == main_name)
                    .unwrap();
                let b = plan
                    .created_tables
                    .iter()
                    .find(|t| t.name == boundary_name)
                    .unwrap();
                let record = registry.records.iter().find(|r| r.uuid == owner).unwrap();
                let dims = registry
                    .records
                    .iter()
                    .filter(|r| r.parent == owner)
                    .count();
                assert_eq!(
                    dims,
                    match mode {
                        Mode::Dimension | Mode::Defined => 1,
                        Mode::TwoDimensions => 2,
                        _ => 0,
                    }
                );
                assert_eq!(main.indexes.len(), if mode == Mode::Shared { 3 } else { 2 });
                assert_eq!(main.indexes[0].unique, dims == 0);
                assert!(main.indexes[1].unique);
                assert_eq!(b.indexes.len(), usize::from(dims > 0));
                assert!(
                    plan.initial_rows
                        .iter()
                        .all(|g| g.table() != main_name && g.table() != boundary_name)
                );
                let slot = index
                    .sections
                    .iter()
                    .find(|s| s.class == registry.classes[record.kind])
                    .unwrap()
                    .entries
                    .iter()
                    .find(|entry| entry.object == owner)
                    .unwrap();
                assert_eq!(
                    slot.types.iter().map(|s| s.index).collect::<Vec<_>>(),
                    [0, 2, 1]
                );
                assert!(sets.sets.iter().any(|(key, members)| key
                    == "90639d75-0c70-4dce-994e-17840d13a3e3"
                    && members.iter().any(|item| {
                        ibcmd_restructure_engine::restructure::caches::type_sets::member_id(item)
                            == Some(&slot.types[1].type_id)
                    })));
                let named = names
                    .entries
                    .iter()
                    .filter(|e| e.object == owner)
                    .collect::<Vec<_>>();
                assert_eq!(named.len(), 2);
                assert_eq!(named[0].table.as_ref().unwrap().number, seq);
                assert_eq!(named[1].table.as_ref().unwrap().number, boundary);
                assert!(
                    xdto.xml
                        .contains(&format!("SequenceRecord.{}", record.name))
                );
                assert!(
                    xdto.xml
                        .contains(&format!("SequenceRecordSet.{}", record.name))
                );
            }
        }
        let err = plan(
            &input(profile, Mode::Empty),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("Sequence"));
        let err = plan(
            &input(profile, Mode::Mismatch),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("Sequence mapped attribute type"));
        let err = plan(
            &input(profile, Mode::Unlimited),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("Sequence dimension physical key"));
        let err = plan(
            &input(profile, Mode::SharedUnlimited),
            &BootstrapOptions {
                profile,
                ..options()
            },
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("indexed Sequence common attribute physical key"));
        for (mode, expected) in [
            (
                Mode::ForeignMapping,
                "Sequence dimension map is not an attribute of a declared recorder",
            ),
            (
                Mode::DuplicateMapping,
                "duplicate Sequence dimension mapped member",
            ),
        ] {
            let err = plan(
                &input(profile, mode),
                &BootstrapOptions {
                    profile,
                    ..options()
                },
            )
            .unwrap_err();
            assert!(format!("{err:#}").contains(expected), "{mode:?}: {err:#}");
        }
    }
    assert!(
        refused.is_empty(),
        "Sequence positive controls refused: {refused:?}"
    );
}

#[test]
fn sequence_record_set_module_requires_a_complete_inventory_and_valid_module() {
    for profile in [BootstrapProfile::Platform83, BootstrapProfile::Platform85] {
        let mut staged = input(profile, Mode::Plain);
        let owner = descriptor_names(&staged, "Sequence").pop().unwrap();
        let name = format!("{owner}.0");
        let blob = ibcmd_module_blob::pack_module_blob_bytes_base_free(
            b"Procedure Probe() Export\r\nEndProcedure\r\n",
            None,
        )
        .unwrap()
        .blob;
        staged.staged_rows.insert(name.clone(), blob.clone());
        let options = BootstrapOptions {
            profile,
            ..options()
        };
        assert!(plan(&staged, &options).is_err());
        regenerate_versions(&mut staged);
        let result = plan(&staged, &options).unwrap();
        assert!(result.asset_rows.contains(&name));
        assert_eq!(staged.staged_rows[&name], blob);
        staged.staged_rows.insert(name, vec![0xff, 0x00]);
        assert!(plan(&staged, &options).is_err());
        staged.staged_rows.remove(&format!("{owner}.0"));
        staged.staged_rows.insert(format!("{owner}.7"), blob);
        regenerate_versions(&mut staged);
        assert!(plan(&staged, &options).is_err());
    }
}
