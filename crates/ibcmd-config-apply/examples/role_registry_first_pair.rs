//! Read-only proof of the registry record editor on matched native
//! first-application Role and multi-family controls. Not an existing-stage
//! apply oracle.
use ibcmd_metadata_blob::{parse_simple_metadata_xml_properties, xml::MetadataXml};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict, root::export::configuration_service_facts,
};
use ibcmd_restructure_engine::{
    restructure::{
        bootstrap::{
            BootstrapProfile, ExistingRootRegistryInput, RootLeafService,
            project_existing_root_registry,
        },
        caches::{
            registry::REGISTRY_ROW,
            root::{collections, kind_of_class},
        },
        names::inflate,
    },
    si::{self, Insertion, NewRecord, RootLeafAddition, RootMember},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const ROLE: &str = "CovObjectRights";

fn registry(folder: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let snapshot: Value = serde_json::from_slice(&fs::read(folder.join("applied-rows.json"))?)?;
    service(&snapshot, "PARAMS", REGISTRY_ROW)
}

fn service(
    snapshot: &Value,
    table: &str,
    name: &str,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let rows = snapshot["services"][table]
        .as_array()
        .ok_or("service table absent")?;
    let parts = rows
        .iter()
        .filter(|row| row["name"].as_str() == Some(name))
        .collect::<Vec<_>>();
    Ok(inflate(&packed_parts(parts)?)?)
}

fn packed_parts(mut parts: Vec<&Value>) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    parts.sort_by_key(|row| row["part"].as_u64().unwrap());
    let mut packed = Vec::new();
    for (index, row) in parts.iter().enumerate() {
        assert_eq!(row["part"].as_u64(), Some(index as u64));
        let hex = row["hex"].as_str().ok_or("missing part")?;
        assert!(hex.len().is_multiple_of(2) && hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
        for at in (0..hex.len()).step_by(2) {
            packed.push(u8::from_str_radix(&hex[at..at + 2], 16)?);
        }
    }
    assert!(!parts.is_empty());
    assert!(
        parts
            .iter()
            .all(|row| row["size"].as_u64() == Some(packed.len() as u64))
    );
    Ok(packed)
}

fn packed_table(
    snapshot: &Value,
    name: &str,
) -> Result<BTreeMap<String, Vec<u8>>, Box<dyn std::error::Error>> {
    let rows = snapshot["services"][name]
        .as_array()
        .ok_or("service table absent")?;
    let mut groups = BTreeMap::<String, Vec<&Value>>::new();
    for part in rows {
        let owner = part["name"].as_str().ok_or("row name absent")?;
        groups.entry(owner.to_owned()).or_default().push(part);
    }
    groups
        .into_iter()
        .map(|(name, parts)| Ok((name, packed_parts(parts)?)))
        .collect()
}

fn closed_cohort(
    profile: BootstrapProfile,
    old: &Path,
    new: &Path,
    retained_family: Option<(&str, &str)>,
) -> Result<(), Box<dyn std::error::Error>> {
    use ibcmd_compiler_families::compiler::families::assets::{
        SourceAssetRegistry, SourceAssetRole,
    };
    use ibcmd_restructure::{
        configuration_service::inflate_complete_row, service_cache::configuration_rows,
    };
    let (root, old_members) = members(old)?;
    let (new_root, new_members) = members(new)?;
    assert_eq!(root, new_root);
    let old_kinds = old_members
        .iter()
        .map(|member| (member.uuid.as_str(), member.class.as_str()))
        .collect::<BTreeMap<_, _>>();
    let new_kinds = new_members
        .iter()
        .map(|member| (member.uuid.as_str(), member.class.as_str()))
        .collect::<BTreeMap<_, _>>();
    let mut selected = old_kinds
        .keys()
        .chain(new_kinds.keys())
        .filter(|id| old_kinds.contains_key(**id) != new_kinds.contains_key(**id))
        .copied()
        .collect::<BTreeSet<_>>();
    let read = |folder: &Path| -> Result<Value, Box<dyn std::error::Error>> {
        Ok(serde_json::from_slice(&fs::read(
            folder.join("applied-rows.json"),
        )?)?)
    };
    let old = read(old)?;
    let new = read(new)?;
    let before = packed_table(&old, "CONFIG")?;
    let after = packed_table(&new, "CONFIG")?;
    if let Some((kind, suffix)) = retained_family {
        let mut retained = 0;
        for (&id, &class) in &old_kinds {
            if kind_of_class(class) != Some(kind) || new_kinds.get(id) != Some(&class) {
                continue;
            }
            let body = format!("{id}.{suffix}");
            if before.get(id) != after.get(id) || before.get(&body) != after.get(&body) {
                retained += 1;
                selected.insert(id);
            }
        }
        assert!(
            retained != 0,
            "retained {kind} control must change an actual descriptor or body"
        );
    }
    let original_params = packed_table(&old, "PARAMS")?;
    let expected_params = packed_table(&new, "PARAMS")?;
    let original = original_params
        .get(REGISTRY_ROW)
        .ok_or("missing old registry")?;
    let expected = expected_params
        .get(REGISTRY_ROW)
        .ok_or("missing expected registry")?;
    // These are two independently initialized native controls, not a
    // measured existing-stage pair. Preserve all unrelated rows from each
    // respective preimage when deriving a membership-only overlay. Never
    // normalize a changed body to equality or accept it in the product.
    let copied = |name: &str| {
        name == root
            || [
                configuration_rows::ROOT,
                configuration_rows::VERSION,
                configuration_rows::VERSIONS,
                configuration_rows::DELETED,
            ]
            .contains(&name)
            || selected.contains(name.split_once('.').map_or(name, |(owner, _)| owner))
    };
    let mut independently_changed_modules = 0;
    for (name, bytes) in &before {
        if copied(name) {
            continue;
        }
        let candidate = after
            .get(name)
            .ok_or("retained row absent from independent control")?;
        if bytes == candidate || inflate_complete_row(bytes)? == inflate_complete_row(candidate)? {
            continue;
        }
        let (owner, suffix) = name
            .rsplit_once('.')
            .ok_or("unrelated retained descriptor differs")?;
        let kind = old_kinds
            .get(owner)
            .and_then(|class| kind_of_class(class))
            .ok_or("changed unrelated owner is not a root member")?;
        assert_eq!(new_kinds.get(owner), old_kinds.get(owner));
        assert_eq!(kind, ibcmd_restructure::service_cache::COMMON_MODULE_KIND);
        assert!(
            SourceAssetRegistry
                .route_by_suffix(kind, suffix)
                .is_some_and(|route| route.role() == SourceAssetRole::Module)
        );
        independently_changed_modules += 1;
    }
    assert!(
        after
            .keys()
            .all(|name| copied(name) || before.contains_key(name))
    );
    if independently_changed_modules != 0 {
        let refusal = project_existing_root_registry(&ExistingRootRegistryInput {
            before: &before,
            effective: &after,
            registry: original,
            profile,
        })
        .unwrap_err();
        assert!(format!("{refusal:#}").contains("unrelated stored row"));
    }
    let overlay = |base: &BTreeMap<String, Vec<u8>>, target: &BTreeMap<String, Vec<u8>>| {
        let mut effective = base.clone();
        effective.retain(|name, _| !copied(name));
        effective.extend(
            target
                .iter()
                .filter(|(name, _)| copied(name))
                .map(|(name, bytes)| (name.clone(), bytes.clone())),
        );
        effective
    };
    let effective_forward = overlay(&before, &after);
    let effective_reverse = overlay(&after, &before);
    let forward = project_existing_root_registry(&ExistingRootRegistryInput {
        before: &before,
        effective: &effective_forward,
        registry: original,
        profile,
    })?;
    let reverse = project_existing_root_registry(&ExistingRootRegistryInput {
        before: &after,
        effective: &effective_reverse,
        registry: expected,
        profile,
    })?;
    assert_eq!(inflate(&forward.registry.bytes)?, inflate(expected)?);
    assert_eq!(inflate(&reverse.registry.bytes)?, inflate(original)?);
    assert_eq!(forward.added, reverse.removed);
    assert_eq!(forward.removed, reverse.added);
    assert_eq!(forward.modified.len(), reverse.modified.len());
    for (change, inverse) in forward.modified.iter().zip(&reverse.modified) {
        assert_eq!(change.before, inverse.after);
        assert_eq!(change.after, inverse.before);
        assert_eq!(change.before_name, inverse.after_name);
        assert_eq!(change.after_name, inverse.before_name);
        assert_eq!(
            (
                change.descriptor_changed,
                change.body_changed,
                change.registry_header_changed
            ),
            (
                inverse.descriptor_changed,
                inverse.body_changed,
                inverse.registry_header_changed
            )
        );
    }
    match (&forward.default_roles, &reverse.default_roles) {
        (Some(a), Some(b)) => {
            assert_eq!(a.before, b.after);
            assert_eq!(a.after, b.before);
        }
        (None, None) => {}
        _ => panic!("default Role inverse differs"),
    }
    assert_eq!(
        forward.root_nonmembership_changed,
        reverse.root_nonmembership_changed
    );
    let role = forward
        .added
        .iter()
        .chain(forward.modified.iter().map(|change| &change.after))
        .filter(|change| matches!(change.service, RootLeafService::RoleSecurity { .. }))
        .count();
    let websocket = forward
        .added
        .iter()
        .chain(forward.modified.iter().map(|change| &change.after))
        .filter(|change| matches!(change.service, RootLeafService::WebSocketRuntime { .. }))
        .count();
    let style = forward
        .added
        .iter()
        .chain(forward.modified.iter().map(|change| &change.after))
        .filter(|change| matches!(change.service, RootLeafService::StyleResource { .. }))
        .count();
    let templates = forward
        .added
        .iter()
        .chain(forward.modified.iter().map(|change| &change.after))
        .filter(|change| {
            matches!(
                change.service,
                RootLeafService::CommonTemplateResource { .. }
            )
        })
        .count();
    let pictures = forward
        .added
        .iter()
        .chain(forward.modified.iter().map(|change| &change.after))
        .filter(|change| {
            matches!(
                change.service,
                RootLeafService::CommonPictureResource { .. }
            )
        })
        .count();
    let predefined = forward
        .added
        .iter()
        .chain(forward.modified.iter().map(|change| &change.after))
        .filter(|change| {
            matches!(
                change.service,
                RootLeafService::WebSocketRuntime { predefined: true }
            )
        })
        .count();
    println!(
        "{profile:?}: complete stored descriptor graphs, {} added / {} removed / {} retained modifications, Role security {role}, Style resource {style}, CommonTemplate resource {templates}, CommonPicture resource {pictures}, WebSocket runtime {websocket} (predefined {predefined}), independent root property transition {}, other root property transition {}, {independently_changed_modules} independently changed module bodies preserved from their own preimage, entire registry exact both directions",
        forward.added.len(),
        forward.removed.len(),
        forward.modified.len(),
        forward.root_nonmembership_changed,
        forward.other_root_nonmembership_changed
    );
    Ok(())
}

/// Bind the traversal to the stored root descriptor, independently of the
/// expected registry. Never use the new registry as the membership source.
fn members(folder: &Path) -> Result<(String, Vec<RootMember>), Box<dyn std::error::Error>> {
    let snapshot: Value = serde_json::from_slice(&fs::read(folder.join("applied-rows.json"))?)?;
    let source = folder.join("source/Configuration.xml");
    let config = if source.is_file() {
        source
    } else {
        folder.join("native-export/Configuration.xml")
    };
    let xml = MetadataXml::parse(&fs::read(config)?)?;
    let uuid = xml
        .object()?
        .attr("uuid")
        .ok_or("root UUID absent")?
        .to_owned();
    let descriptor = service(&snapshot, "CONFIG", &uuid)?;
    let root = parse_row_strict(&descriptor)?;
    let facts = configuration_service_facts(&root)?;
    assert_eq!(facts.uuid, uuid);
    let mut classes = BTreeMap::new();
    for collection in collections(&root) {
        let kind = kind_of_class(&collection.class).ok_or("unknown root class")?;
        assert!(classes.insert(kind, collection.class).is_none());
    }
    let mut out = Vec::new();
    for (kind, ids) in facts.children {
        let class = classes
            .get(kind.as_str())
            .ok_or("no class for root group")?;
        out.extend(ids.into_iter().map(|uuid| RootMember {
            uuid,
            class: class.clone(),
        }));
    }
    Ok((uuid, out))
}

fn additions(
    folder: &Path,
    before: &[RootMember],
    after: &[RootMember],
) -> Result<Vec<RootLeafAddition>, Box<dyn std::error::Error>> {
    let known = before
        .iter()
        .map(|member| member.uuid.as_str())
        .collect::<BTreeSet<_>>();
    let mut missing = after
        .iter()
        .filter(|member| !known.contains(member.uuid.as_str()))
        .map(|member| (member.uuid.as_str(), member))
        .collect::<BTreeMap<_, _>>();
    let mut added = Vec::new();
    let mut source_identities = BTreeSet::new();
    for directory in fs::read_dir(folder.join("source"))? {
        let directory = directory?;
        if !directory.file_type()?.is_dir() {
            continue;
        }
        for entry in fs::read_dir(directory.path())? {
            let entry = entry?;
            if !entry.file_type()?.is_file()
                || entry.path().extension().and_then(|ext| ext.to_str()) != Some("xml")
            {
                continue;
            }
            let header = parse_simple_metadata_xml_properties(&fs::read(entry.path())?)?;
            assert!(
                source_identities.insert(header.uuid.clone()),
                "ambiguous source descriptor UUID"
            );
            if let Some(member) = missing.remove(header.uuid.as_str()) {
                assert_eq!(kind_of_class(&member.class), Some(header.kind.as_str()));
                added.push(RootLeafAddition {
                    member: member.clone(),
                    name: header.name,
                    synonyms: header
                        .synonyms
                        .into_iter()
                        .map(|item| (item.lang, item.content.replace('"', "\"\"")))
                        .collect(),
                    flags: (0, 0),
                });
            }
        }
    }
    assert!(missing.is_empty());
    Ok(added)
}

fn cohort(old: &Path, new: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let (owner, before) = members(old)?;
    let (next_owner, after) = members(new)?;
    assert_eq!(owner, next_owner);
    let added = additions(new, &before, &after)?;
    let original = registry(old)?;
    let expected = registry(new)?;
    let result = si::transition_root_leaves(&original, &owner, &before, &after, &added)?;
    assert_eq!(
        result, expected,
        "whole native registry after cohort addition"
    );
    assert_eq!(
        si::transition_root_leaves(&result, &owner, &after, &before, &[])?,
        original,
        "whole native registry after reverse deletion"
    );
    println!(
        "{} -> {} root members; {} added descriptors, {} -> {} registry classes; both directions exact",
        before.len(),
        after.len(),
        added.len(),
        si::parse(&original)?.classes.len(),
        si::parse(&expected)?.classes.len()
    );
    Ok(())
}

fn role_names(folder: &Path) -> Result<(String, Vec<String>), Box<dyn std::error::Error>> {
    let xml = MetadataXml::parse(&fs::read(folder.join("source/Configuration.xml"))?)?;
    let root = xml.object()?;
    Ok((
        root.attr("uuid").ok_or("root identity absent")?.to_owned(),
        root.child("ChildObjects")
            .ok_or("root children absent")?
            .children_named("Role")
            .map(|node| node.text.trim().to_owned())
            .collect(),
    ))
}

fn descriptor(
    folder: &Path,
    name: &str,
) -> Result<ibcmd_metadata_blob::SimpleMetadataXmlProperties, Box<dyn std::error::Error>> {
    Ok(parse_simple_metadata_xml_properties(&fs::read(
        folder.join(format!("source/Roles/{name}.xml")),
    )?)?)
}

fn check_first_use(main: &si::SiMain) {
    let mut seen_classes = BTreeSet::new();
    let mut seen_records = BTreeSet::new();
    for record in &main.records {
        assert!(seen_records.insert(record.uuid.as_str()));
        if seen_classes.insert(record.kind) {
            assert_eq!(record.kind, seen_classes.len() - 1);
        }
    }
    assert_eq!(seen_classes.len(), main.classes.len());
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let root = PathBuf::from(args.next().ok_or("expected frozen Role control root")?);
    if matches!(
        root.to_str(),
        Some("--closed-cohort" | "--closed-role-retained" | "--closed-common-template-retained")
    ) {
        let profile = match args.next().as_deref().and_then(|value| value.to_str()) {
            Some("8.3.27.2214") => BootstrapProfile::Platform83,
            Some("8.5.1.1529") => BootstrapProfile::Platform85,
            _ => return Err("expected exact 8.3.27.2214 or 8.5.1.1529 profile".into()),
        };
        let old = PathBuf::from(args.next().ok_or("expected old cohort case")?);
        let new = PathBuf::from(args.next().ok_or("expected new cohort case")?);
        assert!(args.next().is_none());
        use ibcmd_compiler_families::compiler::bodies::rights::initial::Layout as Role;
        use ibcmd_restructure::service_cache::COMMON_TEMPLATE_KIND;
        let retained = match root.to_str() {
            Some("--closed-role-retained") => Some((Role::KIND, Role::BODY_SUFFIX)),
            Some("--closed-common-template-retained") => Some((
                COMMON_TEMPLATE_KIND,
                ibcmd_metadata_model::metadata_model::bodies_rows::body_row_suffix(
                    COMMON_TEMPLATE_KIND,
                )
                .ok_or("CommonTemplate storage suffix missing")?,
            )),
            _ => None,
        };
        return closed_cohort(profile, &old, &new, retained);
    }
    if root.as_os_str() == "--cohort" {
        let old = PathBuf::from(args.next().ok_or("expected old cohort case")?);
        let new = PathBuf::from(args.next().ok_or("expected new cohort case")?);
        assert!(args.next().is_none());
        return cohort(&old, &new);
    }
    let role_free = [
        PathBuf::from(args.next().ok_or("expected 8.3.27 role-free control")?),
        PathBuf::from(args.next().ok_or("expected 8.5.1 role-free control")?),
    ];
    assert!(args.next().is_none());
    for (profile, empty) in ["8.3.27.2214", "8.5.1.1529"].into_iter().zip(role_free) {
        let a = root.join(profile).join("empty-role");
        let b = root.join(profile).join("rights-role");
        let c = root.join(profile).join("default-role");
        let before = registry(&a)?;
        let expected = registry(&b)?;
        assert_eq!(expected, registry(&c)?);
        let old = si::parse(&before)?;
        let next = si::parse(&expected)?;
        check_first_use(&old);
        check_first_use(&next);
        let empty_registry = si::parse(&registry(&empty)?)?;
        check_first_use(&empty_registry);
        assert!(role_names(&empty)?.1.is_empty());
        assert!(
            empty_registry
                .classes
                .iter()
                .all(|class| kind_of_class(class) != Some("Role"))
        );
        let (owner, previous_names) = role_names(&a)?;
        let (next_owner, names) = role_names(&b)?;
        assert_eq!(owner, next_owner);
        let pos = names
            .iter()
            .position(|name| name == ROLE)
            .ok_or("new role absent")?;
        assert_eq!(
            names
                .iter()
                .filter(|name| name.as_str() != ROLE)
                .collect::<Vec<_>>(),
            previous_names.iter().collect::<Vec<_>>()
        );
        let role = descriptor(&b, ROLE)?;
        assert_eq!(role.kind, "Role");
        let kinds = old
            .classes
            .iter()
            .enumerate()
            .filter(|(_, class)| kind_of_class(class) == Some(role.kind.as_str()))
            .map(|(kind, _)| kind)
            .collect::<Vec<_>>();
        assert_eq!(kinds.len(), 1, "existing Role class must be unique");
        let kind = kinds[0];
        let predecessor = pos
            .checked_sub(1)
            .map(|i| descriptor(&a, &names[i]))
            .transpose()?;
        let successor = names
            .get(pos + 1)
            .map(|name| descriptor(&a, name))
            .transpose()?;
        let at = old.place(
            &owner,
            kind,
            predecessor.as_ref().map(|prop| prop.uuid.as_str()),
            successor.as_ref().map(|prop| prop.uuid.as_str()),
        )?;
        let record = NewRecord {
            uuid: role.uuid.clone(),
            parent: owner,
            kind,
            name: role.name,
            synonyms: role
                .synonyms
                .into_iter()
                .map(|item| (item.lang, item.content.replace('"', "\"\"")))
                .collect(),
            flags: (0, 0),
        };
        assert_eq!(
            si::insert_records(
                &before,
                &old,
                &[Insertion {
                    at,
                    records: vec![record]
                }]
            )?,
            expected,
            "new Role registry insert"
        );
        let index = next
            .index_of(&role.uuid)
            .ok_or("new Role not in reference registry")?;
        assert_eq!(next.subtree_end(index), index + 1);
        assert_eq!(
            si::edit_records(&expected, &next, &[], &[index])?,
            before,
            "Role registry removal"
        );
        println!(
            "{profile}: {} native classes retained; {} -> {} records; exact insertion/removal and default selection registry; role-free control {} classes and no Role class",
            old.classes.len(),
            old.records.len(),
            next.records.len(),
            empty_registry.classes.len()
        );
    }
    Ok(())
}
