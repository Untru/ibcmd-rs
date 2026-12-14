//! `facbfffe-feb2-4d30-8930-a557b185e5c4.si`: the presentations of the objects, by property.
//!
//! The row is `{0,{<n>,<key>,<value>,...},...}`, eight sections in a fixed order, a section a hash map
//! from an object's uuid to the localized string of **one property** (`{1,<languages>,{"ru","text"}...}`),
//! only for the objects where the property is not empty. Measured sections (section -> property):
//! 1 `ListPresentation`, 2 `ExtendedListPresentation`, 3 `ObjectPresentation`,
//! 4 `ExtendedObjectPresentation`, 7 `Explanation`; 0, 5 and 6 are properties of constants and
//! registers. A section holds the objects of several kinds, filled kind by kind in the platform's
//! kind order ([`CLASS_ORDER`]) and each kind in the order of its root collection.
//!
//! So a text like the "synonym" of a new catalog is **not** what a section 3 entry holds -- it is the
//! object presentation, the *second* localized string of the row (measured: the new catalog of case
//! c has the synonym "Демо: Новый справочник" and the presentation "(не используется) Демо: Общее
//! сведение" copied from the catalog it was made from, and section 3 holds the latter).

use anyhow::{Context, Result, bail};

use crate::metadata_model::brace::{Brace, parse_row, serialize_row};
use crate::restructure::caches::order::iteration_order;
use crate::restructure::caches::root::Collection;

/// The property a section holds, for the reference objects.
pub const PROPERTY_SECTIONS: &[(&str, usize)] = &[
    (
        ibcmd_restructure::service_cache::CONSTANT_EXTENDED_PRESENTATION,
        0,
    ),
    ("ListPresentation", 1),
    ("ExtendedListPresentation", 2),
    ("ObjectPresentation", 3),
    ("ExtendedObjectPresentation", 4),
    ("RecordPresentation", 5),
    ("ExtendedRecordPresentation", 6),
    ("Explanation", 7),
];

/// The kinds of the root in the order the presentations are filled in. Measured as a partial order:
/// ExchangePlan < Catalog < Document < DocumentJournal < InformationRegister < ChartOfAccounts,
/// ChartOfCharacteristicTypes < ChartOfAccounts, Constant < Report < DataProcessor (sections 0-6 of
/// the БСП corpus are reproduced exactly with this list; section 7 is not -- 65 entries of 11 kinds
/// and six keys that are not in the root).
pub const CLASS_ORDER: &[&str] = &[
    "ExchangePlan",
    "Constant",
    ibcmd_restructure::service_cache::COMMON_FORM_KIND,
    "Catalog",
    "Document",
    "DocumentJournal",
    "Enum",
    "Report",
    "DataProcessor",
    "InformationRegister",
    "ChartOfCharacteristicTypes",
    "ChartOfAccounts",
    "ChartOfCalculationTypes",
    "AccumulationRegister",
    "AccountingRegister",
    "CalculationRegister",
    "BusinessProcess",
    "Task",
    "ExternalDataSource",
];

/// One section: key and the value's node, in row order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub entries: Vec<(String, Brace)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Synonyms {
    pub sections: Vec<Section>,
}

/// The keys of a section in the order the platform fills it in: kind by kind ([`CLASS_ORDER`]), each in
/// the order of its root collection. Fails when a key is not an object of a known kind of the root.
pub fn insertion_order<'a>(
    keys: &'a std::collections::BTreeSet<String>,
    collections: &'a [Collection],
    kind_of_class: &dyn Fn(&str) -> Option<&'static str>,
) -> Result<Vec<&'a str>> {
    insertion_order_for(keys, collections, kind_of_class, false)
}

/// Filter criteria precede the other root presentations during initial
/// publication. Their insertion into historical sections is unmeasured.
pub fn initial_insertion_order<'a>(
    keys: &'a std::collections::BTreeSet<String>,
    collections: &'a [Collection],
    kind_of_class: &dyn Fn(&str) -> Option<&'static str>,
) -> Result<Vec<&'a str>> {
    insertion_order_for(keys, collections, kind_of_class, true)
}

fn insertion_order_for<'a>(
    keys: &'a std::collections::BTreeSet<String>,
    collections: &'a [Collection],
    kind_of_class: &dyn Fn(&str) -> Option<&'static str>,
    initial: bool,
) -> Result<Vec<&'a str>> {
    let mut insertion: Vec<&str> = Vec::new();
    let mut placed = std::collections::BTreeSet::new();
    let filter = initial.then_some(ibcmd_restructure::service_cache::filter_service_cache::KIND);
    for kind in filter.into_iter().chain(CLASS_ORDER.iter().copied()) {
        for collection in collections {
            if kind_of_class(&collection.class) != Some(kind) {
                continue;
            }
            for member in &collection.objects {
                if keys.contains(member) {
                    insertion.push(member);
                    placed.insert(member.as_str());
                }
            }
        }
    }
    if let Some(stray) = keys.iter().find(|key| !placed.contains(key.as_str())) {
        bail!("{stray} is not an object of a known kind of the root");
    }
    Ok(insertion)
}

impl Synonyms {
    pub fn parse(text: &[u8]) -> Result<Self> {
        let tree = parse_row(text).context("facbfffe is not brace text")?;
        let outer = tree.as_list().context("facbfffe is not a list")?;
        let Some((zero, sections)) = outer.split_first() else {
            bail!("facbfffe is empty");
        };
        if zero.as_atom() != Some("0") {
            bail!("facbfffe has version {zero:?}");
        }
        let mut out = Vec::with_capacity(sections.len());
        for section in sections {
            let items = section
                .as_list()
                .context("facbfffe holds a non-list section")?;
            let (count, rest) = items
                .split_first()
                .context("facbfffe holds an empty section")?;
            let count: usize = count
                .as_atom()
                .and_then(|count| count.parse().ok())
                .context("facbfffe section has no count")?;
            if rest.len() != 2 * count {
                bail!(
                    "facbfffe section counts {count} entries but has {} items",
                    rest.len()
                );
            }
            let entries = rest
                .chunks(2)
                .map(|pair| {
                    Ok((
                        pair[0]
                            .as_atom()
                            .context("facbfffe key is not a plain token")?
                            .to_owned(),
                        pair[1].clone(),
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            out.push(Section { entries });
        }
        Ok(Self { sections: out })
    }

    pub fn render(&self) -> Vec<u8> {
        let mut items = vec![Brace::atom("0")];
        for section in &self.sections {
            let mut list = vec![Brace::num(section.entries.len() as i64)];
            for (key, value) in &section.entries {
                list.push(Brace::atom(key));
                list.push(value.clone());
            }
            items.push(Brace::List(list));
        }
        serialize_row(&Brace::List(items))
    }

    /// `{1,<n>,{"ru","text"},...}` for the pairs of a localized string.
    pub fn value(pairs: &[(String, String)]) -> Brace {
        let mut items = vec![Brace::num(1), Brace::num(pairs.len() as i64)];
        items.extend(
            pairs
                .iter()
                .map(|(language, text)| Brace::List(vec![Brace::str(language), Brace::str(text)])),
        );
        Brace::List(items)
    }

    /// Adds the presentation `pairs` of `object` to the section of `property`.
    ///
    /// `collections` is the root **after** the change; `kind_of_class` says which kind a root
    /// collection is (by class uuid). The section is rebuilt in the platform's order from its own
    /// keys plus the new one.
    pub fn add_object(
        &mut self,
        property: &str,
        object: &str,
        pairs: &[(String, String)],
        collections: &[Collection],
        kind_of_class: &dyn Fn(&str) -> Option<&'static str>,
    ) -> Result<()> {
        let &(_, index) = PROPERTY_SECTIONS
            .iter()
            .find(|(name, _)| *name == property)
            .with_context(|| format!("facbfffe has no section for {property}"))?;
        if index == 7 {
            bail!(
                "facbfffe section 7 (Explanation) mixes kinds and keys that the root does not list; its order is not decoded"
            );
        }
        self.insert_object(property, object, pairs, collections, kind_of_class, false)
    }

    /// First publication contains only completely known root-owned entries.
    /// Unlike an incremental old section, there are no opaque pre-existing keys.
    pub(crate) fn add_initial_object(
        &mut self,
        property: &str,
        object: &str,
        pairs: &[(String, String)],
        collections: &[Collection],
        kind_of_class: &dyn Fn(&str) -> Option<&'static str>,
    ) -> Result<()> {
        self.insert_object(property, object, pairs, collections, kind_of_class, true)
    }

    /// Prepend initial section-7 (`Explanation`) entries whose owners (such as
    /// top-level and nested subsystems) precede `CLASS_ORDER` in native
    /// insertion order, combining them with any already populated root-owned
    /// entries in one hash table.
    pub(crate) fn prepend_initial_explanations(
        &mut self,
        leading: &[(String, Vec<(String, String)>)],
        collections: &[Collection],
        kind_of_class: &dyn Fn(&str) -> Option<&'static str>,
    ) -> Result<()> {
        if leading.is_empty() {
            return Ok(());
        }
        let property = ibcmd_restructure::service_cache::subsystem_service_cache::SUBSYSTEM_EXPLANATION_PROPERTY;
        let &(_, index) = PROPERTY_SECTIONS
            .iter()
            .find(|(name, _)| *name == property)
            .with_context(|| format!("facbfffe has no section for {property}"))?;
        let section = self
            .sections
            .get(index)
            .with_context(|| format!("facbfffe has no section {index}"))?;
        let existing_keys: std::collections::BTreeSet<String> =
            section.entries.iter().map(|(key, _)| key.clone()).collect();
        let existing_insertion: Vec<String> = if existing_keys.is_empty() {
            Vec::new()
        } else {
            initial_insertion_order(&existing_keys, collections, kind_of_class)
                .with_context(|| format!("facbfffe section {index}"))?
                .into_iter()
                .map(str::to_owned)
                .collect()
        };
        let mut values: std::collections::BTreeMap<String, Brace> =
            section.entries.iter().cloned().collect();
        let mut insertion = Vec::with_capacity(leading.len() + existing_insertion.len());
        let mut seen = existing_keys;
        for (object, pairs) in leading {
            if !seen.insert(object.clone()) {
                bail!("facbfffe section {index} has {object} already");
            }
            let mut value = Self::value(pairs);
            ibcmd_metadata_model::metadata_model::common::crlf_strings(&mut value);
            values.insert(object.clone(), value);
            insertion.push(object.clone());
        }
        insertion.extend(existing_insertion);
        let order = iteration_order(insertion.iter().map(String::as_str))?;
        self.sections[index].entries = order
            .into_iter()
            .map(|key| (key.to_owned(), values[key].clone()))
            .collect();
        Ok(())
    }

    fn insert_object(
        &mut self,
        property: &str,
        object: &str,
        pairs: &[(String, String)],
        collections: &[Collection],
        kind_of_class: &dyn Fn(&str) -> Option<&'static str>,
        initial: bool,
    ) -> Result<()> {
        let &(_, index) = PROPERTY_SECTIONS
            .iter()
            .find(|(name, _)| *name == property)
            .with_context(|| format!("facbfffe has no section for {property}"))?;
        let section = self
            .sections
            .get(index)
            .with_context(|| format!("facbfffe has no section {index}"))?;
        let mut keys: std::collections::BTreeSet<String> =
            section.entries.iter().map(|(key, _)| key.clone()).collect();
        if !keys.insert(object.to_owned()) {
            bail!("facbfffe section {index} has {object} already");
        }
        let mut values: std::collections::BTreeMap<String, Brace> =
            section.entries.iter().cloned().collect();
        values.insert(object.to_owned(), Self::value(pairs));

        let insertion = insertion_order_for(&keys, collections, kind_of_class, initial)
            .with_context(|| format!("facbfffe section {index}"))?;
        let order = iteration_order(insertion.iter().copied())?;
        self.sections[index].entries = order
            .into_iter()
            .map(|key| (key.to_owned(), values[key].clone()))
            .collect();
        Ok(())
    }
}

#[cfg(test)]
mod initial_tests {
    use super::*;

    #[test]
    fn initial_explanation_requires_root_owned_keys_and_keeps_incremental_refusal() {
        let id = "11111111-1111-4111-8111-111111111111";
        let collections = vec![Collection {
            class: crate::restructure::caches::root::CATALOG_CLASS.into(),
            objects: vec![id.into()],
        }];
        let pairs = vec![("en".into(), "Explanation".into())];
        let empty = Synonyms {
            sections: vec![Section { entries: vec![] }; 8],
        };
        let mut initial = empty.clone();
        assert!(
            initial
                .add_object(
                    "Explanation",
                    id,
                    &pairs,
                    &collections,
                    &crate::restructure::caches::root::kind_of_class
                )
                .is_err()
        );
        assert_eq!(initial, empty);
        initial
            .add_initial_object(
                "Explanation",
                id,
                &pairs,
                &collections,
                &crate::restructure::caches::root::kind_of_class,
            )
            .unwrap();
        assert_eq!(
            initial.sections[7].entries,
            vec![(id.into(), Synonyms::value(&pairs))]
        );
        let before = initial.clone();
        assert!(
            initial
                .add_initial_object(
                    "Explanation",
                    "22222222-2222-4222-8222-222222222222",
                    &pairs,
                    &collections,
                    &crate::restructure::caches::root::kind_of_class
                )
                .is_err()
        );
        assert_eq!(initial, before);
    }

    #[test]
    fn prepend_initial_explanations_places_subsystems_before_class_order_and_normalizes_crlf() {
        let catalog = "00000001-0000-4000-8000-000000000001";
        let sub_top = "00000009-0000-4000-8000-000000000002";
        let sub_child = "00000011-0000-4000-8000-000000000003";
        let collections = vec![Collection {
            class: crate::restructure::caches::root::CATALOG_CLASS.into(),
            objects: vec![catalog.into()],
        }];
        let mut synonyms = Synonyms {
            sections: vec![Section { entries: vec![] }; 8],
        };
        synonyms
            .add_initial_object(
                "Explanation",
                catalog,
                &[("en".into(), "Catalog exp".into())],
                &collections,
                &crate::restructure::caches::root::kind_of_class,
            )
            .unwrap();
        synonyms
            .prepend_initial_explanations(
                &[
                    (sub_top.into(), vec![("en".into(), "L1\nL2".into())]),
                    (sub_child.into(), vec![("en".into(), "Child".into())]),
                ],
                &collections,
                &crate::restructure::caches::root::kind_of_class,
            )
            .unwrap();
        // All three collide in bucket 1: insertion order (sub_top, sub_child, catalog)
        // produces reverse dump order (catalog, sub_child, sub_top).
        let keys: Vec<&str> = synonyms.sections[7]
            .entries
            .iter()
            .map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(keys, vec![catalog, sub_child, sub_top]);
        assert_eq!(
            synonyms.sections[7].entries[2].1,
            Synonyms::value(&[("en".into(), "L1\r\nL2".into())])
        );
        // Duplicate key is refused.
        assert!(
            synonyms
                .prepend_initial_explanations(
                    &[(sub_top.into(), vec![("en".into(), "Dup".into())])],
                    &collections,
                    &crate::restructure::caches::root::kind_of_class,
                )
                .is_err()
        );
    }
}
