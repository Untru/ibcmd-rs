//! Pure construction and admission of an authored unsigned creation graph.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{legacy_version::InfobaseConfigSourceVersion, test_scratch::TestScratch};
    use ibcmd_core::storage::Sha256Digest;
    use ibcmd_metadata_model::metadata_model::{
        extension_create::{CreatedExtensionIdentities, create_default_extension_descriptors},
        xml::MetadataXml,
    };
    use ibcmd_mssql_extensions::cas::{CasHash, CasManifest, CasStorageRow};
    use ibcmd_schema::extension_registry::{
        ExtensionCreationDefaults, ExtensionCreationProfile, ExtensionCreationPurpose,
    };
    use ibcmd_xml::config_dump_info::ConfigDumpInfo;
    use std::{
        collections::{BTreeMap, BTreeSet},
        fs,
    };
    use uuid::Uuid;

    fn ids() -> CreatedExtensionIdentities {
        // The fixed v4 IDs used to normalize the independently frozen
        // native witnesses, not IDs from an actual database.
        let id = |n| Uuid::from_u128(0x00000000_0000_4000_8000_000000000000 + n);
        CreatedExtensionIdentities {
            configuration: id(1),
            contained: std::array::from_fn(|i| id(i as u128 + 2)),
            role: id(9),
            default_language: id(10),
        }
    }

    #[test]
    fn complete_unsigned_default_graphs_bind_all_six_normalized_descriptors() {
        // Frozen normalized root/role hashes from
        // evidence/native-extension-create-descriptors-20261203.md. They
        // are independent of our generated manifest and deflate encoding.
        let roots = [
            [
                "7d4173c0bfb36ad260af86de5000f031b9e18739cd179495c26c04b282b2f2f3",
                "393f06ffa34bd3238527aeedbc517ea44ea1f902885027280ffe0a1496a04dff",
                "501d2483a932772ba710e5b9c8555f94a3aeff573415b9bc229c31e86a692dc4",
            ],
            [
                "6fad7a048639b80ab13ba76927838e60b255b9849d4a57617ea0a25febca333f",
                "326dd02c923bf8284a28a1d8cacb0c807dd7635ce5ab0bda68ebc2a1da8f1060",
                "7317cdc0fa924227f237c661876bac8e1ee9524cbbc688241797ab36e6551c2d",
            ],
        ];
        let role = "c38fe14e5b57752c0c19c4382dbc368ee4408f1896dbc13b76e54b9e05f3c9d7";
        let ids = ids();
        let configuration_name = ids.configuration.to_string();
        let role_name = ids.role.to_string();
        for ((profile, format), roots) in [
            (ExtensionCreationProfile::V8327, 80327),
            (ExtensionCreationProfile::V851529, 80501),
        ]
        .into_iter()
        .zip(roots)
        {
            for (purpose, root) in ExtensionCreationPurpose::ALL.into_iter().zip(roots) {
                let graph =
                    create_unsigned_graph(profile, purpose, "CreatedExtension", &ids).unwrap();
                assert_eq!(graph.cas_rows().len(), 3);
                let physical: BTreeMap<_, _> = graph
                    .cas_rows()
                    .iter()
                    .map(|row| {
                        assert_eq!(CasHash::for_packed_bytes(&row.packed), row.hash);
                        (row.hash, row.packed.as_slice())
                    })
                    .collect();
                assert_eq!(physical.len(), 3);
                let manifest = CasManifest::decode_bounded(physical[&graph.root_hash()]).unwrap();
                assert_eq!(manifest.identity().storage_format, format);
                assert_eq!(manifest.identity().configuration_id, ids.configuration);
                assert!(manifest.identity().descriptor.is_empty());
                assert_eq!(manifest.entries().len(), 2);
                assert_eq!(
                    manifest
                        .entries()
                        .iter()
                        .map(|entry| entry.logical_name.as_str())
                        .collect::<BTreeSet<_>>(),
                    BTreeSet::from([configuration_name.as_str(), role_name.as_str()])
                );
                assert_eq!(
                    manifest
                        .referenced_hashes()
                        .into_iter()
                        .chain([graph.root_hash()])
                        .collect::<BTreeSet<_>>(),
                    physical.keys().copied().collect()
                );
                let image = graph.image();
                assert_eq!(
                    image.source_profile().unwrap().as_str(),
                    "storage:own-unsigned-extension"
                );
                let entries = image
                    .entries()
                    .iter()
                    .map(|entry| (entry.logical_key().as_str(), entry))
                    .collect::<BTreeMap<_, _>>();
                assert_eq!(entries.len(), 2);
                for row in manifest.entries() {
                    let entry = entries[row.logical_name.as_str()];
                    assert_eq!(entry.packed_payload(), physical[&row.content_hash]);
                    assert_eq!(entry.raw_header(), row.content_hash.as_bytes());
                }
                assert_eq!(
                    Sha256Digest::for_bytes(
                        entries[configuration_name.as_str()].unpacked_payload()
                    )
                    .to_string(),
                    root
                );
                assert_eq!(
                    Sha256Digest::for_bytes(entries[role_name.as_str()].unpacked_payload())
                        .to_string(),
                    role
                );
            }
        }
    }

    #[test]
    fn unsigned_creation_graph_rejects_invalid_or_unrelated_addresses_and_preimages() {
        let profile = ExtensionCreationProfile::V8327;
        let purpose = ExtensionCreationPurpose::Patch;
        let ids = ids();
        let graph = create_unsigned_graph(profile, purpose, "CreatedExtension", &ids).unwrap();
        let expected =
            create_default_extension_descriptors(profile, purpose, "CreatedExtension", &ids)
                .unwrap();
        let root = graph.root_hash();
        let rows = graph.cas_rows().to_vec();
        let check = |root, rows| validate_unsigned_graph(profile, &expected, root, rows);
        assert!(check(root, rows.clone()).is_ok());
        let mut missing = rows.clone();
        missing.remove(missing.iter().position(|row| row.hash != root).unwrap());
        assert!(check(root, missing).is_err());
        let mut extra = rows.clone();
        let unrelated = ibcmd_module_blob::deflate_raw(b"authored unrelated content").unwrap();
        extra.push(CasStorageRow::new(
            CasHash::for_packed_bytes(&unrelated),
            unrelated,
        ));
        assert!(check(root, extra).is_err());
        let mut duplicate = rows.clone();
        duplicate[1] = duplicate[0].clone();
        assert!(check(root, duplicate).is_err());
        let mut wrong_bytes = rows.clone();
        wrong_bytes
            .iter_mut()
            .find(|row| row.hash != root)
            .unwrap()
            .packed
            .push(0);
        assert!(check(root, wrong_bytes).is_err());
        assert!(check(CasHash::for_packed_bytes(b"wrong root"), rows.clone()).is_err());
        // A completely valid CAS graph for a different explicit purpose is
        // not the authored preimage. All addresses match their bytes, so
        // hash-only validation would incorrectly accept the other graph.
        let other = create_unsigned_graph(
            profile,
            ExtensionCreationPurpose::AddOn,
            "CreatedExtension",
            &ids,
        )
        .unwrap();
        assert!(check(other.root_hash(), other.cas_rows().to_vec()).is_err());
        assert!(
            validate_unsigned_graph(ExtensionCreationProfile::V851529, &expected, root, rows)
                .is_err()
        );
        let mut bad = ids.clone();
        bad.default_language = bad.role;
        assert!(create_unsigned_graph(profile, purpose, "CreatedExtension", &bad).is_err());
        assert!(create_unsigned_graph(profile, purpose, "bad/name", &ids).is_err());
    }

    #[test]
    fn unsigned_creation_graph_renders_all_six_authored_source_trees() {
        let scratch = TestScratch::new("ibcmd-unsigned-creation-graph");
        let mut roots = BTreeSet::new();
        for profile in ExtensionCreationProfile::ALL {
            let version = match profile {
                ExtensionCreationProfile::V8327 => InfobaseConfigSourceVersion::V2_20,
                ExtensionCreationProfile::V851529 => InfobaseConfigSourceVersion::V2_21,
            };
            for (purpose, purpose_xml) in [
                (ExtensionCreationPurpose::Patch, "Patch"),
                (ExtensionCreationPurpose::Customization, "Customization"),
                (ExtensionCreationPurpose::AddOn, "AddOn"),
            ] {
                let ids = CreatedExtensionIdentities::fresh();
                let name = "ТестРасширение_1";
                let graph = create_unsigned_graph(profile, purpose, name, &ids).unwrap();
                assert!(roots.insert(graph.root_hash()));
                let output = scratch.join(format!("{profile:?}-{purpose:?}"));
                let report = crate::mssql_dump::extension::export_extension_image_to_source(
                    graph.image(),
                    &output,
                    version,
                    None,
                )
                .unwrap();
                assert_eq!((report.storage.failed, report.storage.opaque), (0, 0));
                let role_path = format!("Roles/{}.xml", ExtensionCreationDefaults::ROLE_NAME);
                let files = walkdir::WalkDir::new(&output)
                    .into_iter()
                    .map(Result::unwrap)
                    .filter(|entry| entry.file_type().is_file())
                    .map(|entry| {
                        entry
                            .path()
                            .strip_prefix(&output)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/")
                    })
                    .collect::<BTreeSet<_>>();
                assert_eq!(
                    files,
                    BTreeSet::from([
                        "Configuration.xml".to_owned(),
                        "ConfigDumpInfo.xml".to_owned(),
                        role_path.clone()
                    ])
                );
                let document =
                    MetadataXml::parse(&fs::read(output.join("Configuration.xml")).unwrap())
                        .unwrap();
                assert_eq!(document.version(), Some(profile.xml_dialect()));
                let root = document.object().unwrap();
                assert_eq!(root.name, "Configuration");
                assert_eq!(
                    root.attr("uuid"),
                    Some(ids.configuration.to_string().as_str())
                );
                let properties = root.child("Properties").unwrap();
                assert_eq!(properties.child_text("Name"), Some(name));
                assert_eq!(
                    properties.child_text("ConfigurationExtensionPurpose"),
                    Some(purpose_xml)
                );
                let children = root.child("ChildObjects").unwrap();
                assert_eq!(children.children.len(), 1);
                assert_eq!(
                    children.child_text("Role"),
                    Some(ExtensionCreationDefaults::ROLE_NAME)
                );
                let internal = root.child("InternalInfo").unwrap();
                assert_eq!(
                    internal
                        .children_named("ContainedObject")
                        .map(|c| Uuid::parse_str(c.child_text("ObjectId").unwrap()).unwrap())
                        .collect::<Vec<_>>(),
                    ids.contained
                );
                let role = MetadataXml::parse(&fs::read(output.join(role_path)).unwrap()).unwrap();
                assert_eq!(role.version(), document.version());
                let role = role.object().unwrap();
                assert_eq!(role.name, "Role");
                assert_eq!(role.attr("uuid"), Some(ids.role.to_string().as_str()));
                assert_eq!(
                    role.child("Properties").unwrap().child_text("Name"),
                    Some(ExtensionCreationDefaults::ROLE_NAME)
                );
                let cdi =
                    ConfigDumpInfo::parse(&fs::read(output.join("ConfigDumpInfo.xml")).unwrap())
                        .unwrap();
                assert_eq!(cdi.format_version.as_deref(), document.version());
                assert_eq!(cdi.layout.as_deref(), Some("Hierarchical"));
                let image = graph.image();
                let by_id = image
                    .entries()
                    .iter()
                    .map(|entry| {
                        (
                            entry.logical_key().as_str(),
                            CasHash::for_packed_bytes(entry.packed_payload()).to_hex(),
                        )
                    })
                    .collect::<BTreeMap<_, _>>();
                assert_eq!(cdi.entries.len(), 2);
                let identities = cdi
                    .entries
                    .into_iter()
                    .map(|entry| {
                        assert!(entry.children.is_empty());
                        assert_eq!(entry.config_version, by_id[entry.id.as_str()]);
                        (entry.name, entry.id)
                    })
                    .collect::<BTreeMap<_, _>>();
                assert_eq!(
                    identities,
                    BTreeMap::from([
                        (
                            format!("Configuration.{name}"),
                            ids.configuration.to_string()
                        ),
                        (
                            format!("Role.{}", ExtensionCreationDefaults::ROLE_NAME),
                            ids.role.to_string()
                        )
                    ])
                );
            }
        }
    }
}
