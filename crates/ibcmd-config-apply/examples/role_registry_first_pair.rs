//! Read-only proof of the registry record editor on matched native
//! first-application Role and multi-family controls. Not an existing-stage
//! apply oracle.
use ibcmd_metadata_blob::{parse_simple_metadata_xml_properties, xml::MetadataXml};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict, root::export::configuration_service_facts,
};
use ibcmd_restructure_engine::{
    restructure::{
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
    let mut parts = rows
        .iter()
        .filter(|row| row["name"].as_str() == Some(name))
        .collect::<Vec<_>>();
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
    Ok(inflate(&packed)?)
}

/// Bind the traversal to the stored root descriptor, independently of the
/// expected registry. Never use the new registry as the membership source.
fn members(folder: &Path) -> Result<(String, Vec<RootMember>), Box<dyn std::error::Error>> {
    let snapshot: Value = serde_json::from_slice(&fs::read(folder.join("applied-rows.json"))?)?;
    let xml = MetadataXml::parse(&fs::read(folder.join("source/Configuration.xml"))?)?;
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
