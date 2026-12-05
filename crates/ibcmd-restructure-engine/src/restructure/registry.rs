//! The object registry (`Params` `1a621f0f-....si`, the "search information" of the configuration): a
//! pre-order list of every metadata object, `uuid, owner uuid, kind, "name", {synonyms}, flag, flag`.
//! The kind is the index of the object's class id in the row's own class list; the count in the header is
//! the number of records.
//!
//! A new attribute of a catalog or a document is one more record (kind 36 and 41 in the БСП, flags `0,0`)
//! among its owner's children: after the previous attribute in metadata order, or, when it is the first,
//! between the groups the other owners of the kind list before and after the attributes. The editing is
//! the apply track's [`crate::mssql_config_apply::si`] (measured there for new forms and templates); this
//! module only says where the attributes go. Measured on case a2 and on the native twin of the types case
//! (`docs/apply/restructuring.md`).

use std::collections::BTreeSet;

use anyhow::{Context, Result};

use crate::mssql_config_apply::si::{self, Insertion, NewRecord};
use crate::restructure::catalog::AttributeFacts;
use crate::restructure::object::ObjectKind;

/// The `Params` row of the registry.
pub const REGISTRY_ROW: &str = "1a621f0f-5568-4183-bd9f-f6ef670e7090.si";
/// The row of the versions of the `*.si` rows.
pub const VERSIONS_ROW: &str = "siVersions";

/// The registry text with the records of the added attributes of one object.
pub struct ObjectAdditions<'a> {
    pub kind: ObjectKind,
    pub owner: &'a str,
    /// All the attributes of the object, in metadata order, as the staged descriptor lists them.
    pub attributes: &'a [AttributeFacts],
    /// The uuids of the new ones.
    pub added: &'a BTreeSet<String>,
}

/// The records for the added attributes, at their places; the count follows. Nothing else changes.
pub fn add_attributes(text: &[u8], objects: &[ObjectAdditions<'_>]) -> Result<Vec<u8>> {
    let main = si::parse(text).context("the object registry does not parse")?;
    let missing = objects
        .iter()
        .filter(|object| !object.added.is_empty())
        .map(|object| object.kind.attribute_class())
        .filter(|class| main.kind_of_class(class).is_none())
        .collect::<Vec<_>>();
    let extended = crate::si::append_classes(text, &missing)?;
    let text = extended.as_slice();
    let main = si::parse(text).context("the extended object registry does not parse")?;
    let mut insertions = Vec::new();
    for object in objects.iter().filter(|object| !object.added.is_empty()) {
        let kind = main
            .kind_of_class(object.kind.attribute_class())
            .with_context(|| {
                format!(
                    "the registry has no class {} for the attributes of a {}",
                    object.kind.attribute_class(),
                    object.kind.label()
                )
            })?;
        // The new attributes that follow the same existing one go in together, in metadata order.
        let mut previous: Option<&AttributeFacts> = None;
        let mut pending: Vec<&AttributeFacts> = Vec::new();
        let mut flush = |previous: Option<&AttributeFacts>,
                         next: Option<&AttributeFacts>,
                         pending: &mut Vec<&AttributeFacts>|
         -> Result<()> {
            if pending.is_empty() {
                return Ok(());
            }
            let at = if object.kind == ObjectKind::InformationRegister
                && previous.is_none()
                && next.is_none()
            {
                // Exact order from initial register publication. Even a
                // first Attribute in a database has a retained Dimension
                // anchor; the register's complete census was checked by the
                // planner before and is checked again after the splice.
                use ibcmd_restructure::schema::information_register_layout as layout;
                let owner = main
                    .index_of(object.owner)
                    .context("register registry owner absent")?;
                let dimension = main
                    .kind_of_class(layout::DIMENSION_CLASS)
                    .context("register registry dimension class absent")?;
                main.children(owner)
                    .into_iter()
                    .find(|&child| main.records[child].kind == dimension)
                    .context("register registry dimension anchor absent")?
            } else {
                main.place(
                    object.owner,
                    kind,
                    previous.map(|attribute| attribute.uuid.as_str()),
                    next.map(|attribute| attribute.uuid.as_str()),
                )?
            };
            let records = pending
                .drain(..)
                .map(|attribute| NewRecord {
                    uuid: attribute.uuid.clone(),
                    parent: object.owner.to_owned(),
                    kind,
                    name: attribute.name.clone(),
                    synonyms: attribute.synonyms.clone(),
                    flags: (0, 0),
                })
                .collect();
            insertions.push(Insertion { at, records });
            Ok(())
        };
        for attribute in object.attributes {
            if object.added.contains(&attribute.uuid) {
                pending.push(attribute);
            } else {
                flush(previous, Some(attribute), &mut pending)?;
                previous = Some(attribute);
            }
        }
        flush(previous, None, &mut pending)?;
    }
    let result = si::insert_records(text, &main, &insertions)?;
    crate::si::canonical_classes(&result)
}

/// Retire bound attribute records and their class when its last use
/// disappears. Surviving records keep their exact bytes except for remapped
/// numeric class indices.
pub fn remove_attributes(text: &[u8], removed: &BTreeSet<String>) -> Result<Vec<u8>> {
    crate::si::retire_leaf_classes(text, removed)
}

/// `siVersions` with a new version for each named row.
pub fn bump_versions(text: &[u8], rows: &[&str]) -> Result<Vec<u8>> {
    let mut out = text.to_vec();
    for row in rows {
        out = si::set_si_version(&out, row, uuid::Uuid::new_v4())?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NIL: &str = "00000000-0000-0000-0000-000000000000";
    const CONFIGURATION: &str = "66193438-abc5-410b-a1f1-a204102d1a62";
    const CATALOG: &str = "5eab8a1b-070f-4dcf-bdcc-a259c62c3693";

    fn attribute(index: usize) -> String {
        format!("a1a1a1a1-0000-4000-8000-00000000000{index}")
    }

    fn record(uuid: &str, parent: &str, kind: usize, name: &str) -> String {
        format!("{uuid},{parent},{kind},\"{name}\",\n{{1,1,\n{{\"ru\",\"{name}\"}}\n}},0,0")
    }

    /// A configuration, a catalog with four attributes, another catalog.
    fn sample() -> String {
        let mut records = vec![
            record(CONFIGURATION, NIL, 0, "Конфигурация"),
            record(CATALOG, CONFIGURATION, 1, "Справочник"),
        ];
        for index in 1..=4 {
            records.push(record(
                &attribute(index),
                CATALOG,
                2,
                &format!("Реквизит{index}"),
            ));
        }
        records.push(record(
            "b2b2b2b2-0000-4000-8000-000000000001",
            CONFIGURATION,
            1,
            "Другой",
        ));
        format!(
            "\u{feff}{{4,\r\n{{3,cf4abeab-37b2-11d4-940f-008048da11f9,cf4abea6-37b2-11d4-940f-008048da11f9,cf4abea7-37b2-11d4-940f-008048da11f9}},\r\n{{{},{}}}\r\n}}",
            records.len(),
            records.join(",")
        )
        .replace('\n', "\r\n")
        .replace("\r\r\n", "\r\n")
    }

    fn names(text: &[u8]) -> Vec<String> {
        si::parse(text)
            .unwrap()
            .records
            .iter()
            .map(|record| record.name.clone())
            .collect()
    }

    fn scalar_attribute() -> AttributeFacts {
        let pattern = "{\"Pattern\",{\"S\",20,0}}";
        AttributeFacts {
            uuid: attribute(1),
            name: "FirstAttribute".into(),
            pattern: pattern.into(),
            indexing: Some(0),
            usage: Some(2),
            pattern_node: ibcmd_restructure::brace::parse_row(pattern.as_bytes()).unwrap(),
            synonyms: vec![],
        }
    }

    #[test]
    fn the_first_attribute_class_remaps_later_families_without_changing_records() {
        let document = "d2d2d2d2-0000-4000-8000-000000000001";
        let configuration_class = "cf4abeab-37b2-11d4-940f-008048da11f9";
        let catalog_class = "cf4abea6-37b2-11d4-940f-008048da11f9";
        let document_class = "061d872a-5787-460e-95ac-ed74ea3a3e84";
        let before = format!(
            "\u{feff}{{4,\r\n{{3,{configuration_class},{catalog_class},{document_class}}},\r\n{{3,{},{},{}}}\r\n}}",
            record(CONFIGURATION, NIL, 0, "Configuration"),
            record(CATALOG, CONFIGURATION, 1, "Catalog"),
            record(document, CONFIGURATION, 2, "Document"),
        );
        let attributes = [scalar_attribute()];
        let output = add_attributes(
            before.as_bytes(),
            &[ObjectAdditions {
                kind: ObjectKind::Catalog,
                owner: CATALOG,
                attributes: &attributes,
                added: &BTreeSet::from([attribute(1)]),
            }],
        )
        .unwrap();
        let main = si::parse(&output).unwrap();
        assert_eq!(
            main.classes,
            [
                configuration_class,
                catalog_class,
                ObjectKind::Catalog.attribute_class(),
                document_class
            ]
        );
        assert_eq!(
            main.records
                .iter()
                .map(|record| record.kind)
                .collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        assert_eq!(main.records[3].uuid, document);
        let expected_document = record(document, CONFIGURATION, 3, "Document");
        assert_eq!(
            &output[main.records[3].start..main.records[3].end],
            expected_document.as_bytes()
        );
    }

    #[test]
    fn the_first_document_attribute_is_registered_without_changing_existing_classes() {
        let configuration_class = "cf4abeab-37b2-11d4-940f-008048da11f9";
        let document_class = crate::restructure::caches::root::class_of_kind("Document").unwrap();
        let before = format!(
            "{{4,{{2,{configuration_class},{document_class}}},{{2,{},{}}}}}",
            record(CONFIGURATION, NIL, 0, "Configuration"),
            record(CATALOG, CONFIGURATION, 1, "Document"),
        );
        let mut attributes = [scalar_attribute()];
        attributes[0].usage = None;
        let output = add_attributes(
            before.as_bytes(),
            &[ObjectAdditions {
                kind: ObjectKind::Document,
                owner: CATALOG,
                attributes: &attributes,
                added: &BTreeSet::from([attribute(1)]),
            }],
        )
        .unwrap();
        let main = si::parse(&output).unwrap();
        assert_eq!(
            main.classes,
            [
                configuration_class,
                document_class,
                ObjectKind::Document.attribute_class()
            ]
        );
        assert_eq!(main.records[2].parent, CATALOG);
        assert_eq!(main.records[2].kind, 2);
        assert_eq!(
            &output[main.records[1].start..main.records[1].end],
            record(CATALOG, CONFIGURATION, 1, "Document").as_bytes()
        );
    }

    #[test]
    fn retiring_the_last_class_allows_an_independent_next_first_attribute() {
        let owners = [
            (ObjectKind::CharacteristicChart, "Characteristic"),
            (ObjectKind::AccountChart, "Accounts"),
            (ObjectKind::CalculationChart, "Calculation"),
            (ObjectKind::BusinessProcess, "Process"),
            (ObjectKind::Task, "Task"),
        ];
        let owner_ids = (0..owners.len())
            .map(|n| uuid::Uuid::from_u128(0x1720 + n as u128).to_string())
            .collect::<Vec<_>>();
        let configuration_class = ibcmd_restructure::service_cache::CONFIGURATION_CLASS;
        let classes = std::iter::once(configuration_class)
            .chain(owners.iter().map(|(kind, _)| {
                ibcmd_metadata_model::metadata_model::export::names::root_class_kinds()
                    .iter()
                    .find_map(|(class, candidate)| {
                        (*candidate == kind.metadata_kind()).then_some(*class)
                    })
                    .unwrap()
            }))
            .collect::<Vec<_>>();
        let records = std::iter::once(record(CONFIGURATION, NIL, 0, "Configuration"))
            .chain(
                owners
                    .iter()
                    .zip(&owner_ids)
                    .enumerate()
                    .map(|(i, ((_, name), id))| record(id, CONFIGURATION, i + 1, name)),
            )
            .collect::<Vec<_>>();
        let before = format!(
            "{{4,{{{},{}}},{{{},{}}}}}",
            classes.len(),
            classes.join(","),
            records.len(),
            records.join(",")
        );
        let mut current = before.as_bytes().to_vec();
        for (i, (kind, _)) in owners.iter().enumerate() {
            let mut attr = scalar_attribute();
            attr.uuid = uuid::Uuid::from_u128(0x1730 + i as u128).to_string();
            attr.name = format!("Field{i}");
            attr.usage = (*kind == ObjectKind::CharacteristicChart).then_some(0);
            let added = BTreeSet::from([attr.uuid.clone()]);
            current = add_attributes(
                &current,
                &[ObjectAdditions {
                    kind: *kind,
                    owner: &owner_ids[i],
                    attributes: std::slice::from_ref(&attr),
                    added: &added,
                }],
            )
            .unwrap();
            let main = si::parse(&current).unwrap();
            assert_eq!(main.classes.len(), classes.len() + 1);
            assert_eq!(
                main.classes[main.records[main.index_of(&attr.uuid).unwrap()].kind],
                kind.attribute_class()
            );
            current = remove_attributes(&current, &added).unwrap();
            assert_eq!(
                current,
                before.as_bytes(),
                "last member retires its class while restoring unrelated records"
            );
        }
    }

    #[test]
    fn a_new_class_does_not_guess_its_order_relative_to_other_child_groups() {
        let section = "e0000000-0000-4000-8000-000000000001";
        let configuration_class = "cf4abeab-37b2-11d4-940f-008048da11f9";
        let catalog_class = crate::restructure::caches::root::class_of_kind("Catalog").unwrap();
        let section_class = crate::restructure::catalog::TABULAR_SECTIONS;
        let before = format!(
            "{{4,{{3,{configuration_class},{catalog_class},{section_class}}},{{3,{},{},{}}}}}",
            record(CONFIGURATION, NIL, 0, "Configuration"),
            record(CATALOG, CONFIGURATION, 1, "Catalog"),
            record(section, CATALOG, 2, "Section"),
        );
        let attributes = [scalar_attribute()];
        let error = add_attributes(
            before.as_bytes(),
            &[ObjectAdditions {
                kind: ObjectKind::Catalog,
                owner: CATALOG,
                attributes: &attributes,
                added: &BTreeSet::from([attribute(1)]),
            }],
        )
        .unwrap_err();
        assert!(error.to_string().contains("order"), "{error:#}");
        assert_eq!(si::parse(before.as_bytes()).unwrap().records.len(), 3);
    }

    #[test]
    fn removed_attributes_take_their_records_and_the_count_with_them() {
        let text = sample();
        let removed = |indexes: &[usize]| -> BTreeSet<String> {
            indexes.iter().map(|index| attribute(*index)).collect()
        };
        let all = names(text.as_bytes());
        assert_eq!(all.len(), 7);
        // The first, a middle, the last of the attributes, two in a row, and all of them.
        for (indexes, gone) in [
            (vec![1], vec!["Реквизит1"]),
            (vec![3], vec!["Реквизит3"]),
            (vec![4], vec!["Реквизит4"]),
            (vec![2, 3], vec!["Реквизит2", "Реквизит3"]),
            (
                vec![1, 2, 3, 4],
                vec!["Реквизит1", "Реквизит2", "Реквизит3", "Реквизит4"],
            ),
        ] {
            let out = remove_attributes(text.as_bytes(), &removed(&indexes)).unwrap();
            let kept: Vec<String> = all
                .iter()
                .filter(|name| !gone.contains(&name.as_str()))
                .cloned()
                .collect();
            assert_eq!(names(&out), kept, "{indexes:?}");
            // the header count is the number of records, the text before the first record is unchanged
            let out = String::from_utf8(out).unwrap();
            assert!(
                out.contains(&format!("{{{},{CONFIGURATION}", kept.len())),
                "{indexes:?}"
            );
        }
        // The record of the last attribute of the whole list goes with the separator before it.
        let mut last = text.clone();
        last = last.replace(
            "b2b2b2b2-0000-4000-8000-000000000001",
            "a1a1a1a1-0000-4000-8000-000000000009",
        );
        let out = remove_attributes(
            last.as_bytes(),
            &BTreeSet::from(["a1a1a1a1-0000-4000-8000-000000000009".to_owned()]),
        )
        .unwrap();
        assert_eq!(names(&out).len(), 6);
        // Refusals: an unknown record, an owner with descendants, nothing to remove is no change.
        assert!(remove_attributes(text.as_bytes(), &BTreeSet::from([NIL.to_owned()])).is_err());
        assert!(remove_attributes(text.as_bytes(), &BTreeSet::from([CATALOG.to_owned()])).is_err());
        assert_eq!(
            remove_attributes(text.as_bytes(), &BTreeSet::new()).unwrap(),
            text.as_bytes()
        );
    }
}
