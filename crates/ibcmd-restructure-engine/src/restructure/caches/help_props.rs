//! `c4629235-4823-4320-b8b5-1d08f4c6d612.si`: properties of the metadata objects the platform looks up
//! by uuid (help references, the type of the reference, a few flags of the object's editor).
//!
//! The row is `{0,{<n>,<key>,<count>,(<property id>,<value>) x count,...}}`, one hash map over the
//! objects **and their nested elements** (2376 keys in the БСП corpus, 4096 buckets). For a
//! catalog the entry is:
//!
//! | id | value | source |
//! |---|---|---|
//! | 2 | `{"N",<EditType>}` | slot `EditType` |
//! | 5 | `{"B",<Hierarchical>}` | slot `Hierarchical` |
//! | 6 | `{"N",<HierarchyType>}` | slot `HierarchyType` |
//! | 21 | `{"N",<SubordinationUse>}` | slot `SubordinationUse` |
//! | 10 | `{"B",1}` | `ChoiceMode=QuickChoice`, or `ChoiceMode=BothWays` and `QuickChoice` is 1 |
//! | 0 | `{"S","v8config://v8cfgHelp/mdobject/id<uuid>/038b5c85-fb1c-4082-9c4c-e69f8928bf3a"}` | only when the object has a help page (a `Config` row `<uuid>.1`) |
//! | 3 | `{"#",fc01b5df-97fe-449b-83d4-218a090e681e,<Ref TypeId>}` | the `Ref` generated type |
//! | 24 | `{"#",9cd510d6-...,{0,N,{"#",157fa490-...,{1,<set>}}...}}` | the type sets that mention the object; an object nothing refers to has none |
//!
//! **Order.** The entries are in the iteration order of the map, and that depends on the insertion order
//! of all 2376 keys, which is *not* the root's order (measured: the tail of the row has the
//! nested elements of documents, data processors and registers interleaved). A new catalog changes
//! the position of a few other entries (case c: 5 of 2377 moved, apart from the new one) and these
//! moves are not reproducible without that order, so [`HelpProps::add_entry_approximately`] puts
//! the new key where the *table* puts a key inserted last and reports that the row is not
//! byte-exact. The row is a cache the platform tolerates stale (measured, `docs/apply/restructuring.md`
//! 12.5); it rewrites it at the next native apply.

use anyhow::{Context, Result, bail, ensure};
use ibcmd_restructure::descriptor::{
    CHOICE_MODE_BOTH_WAYS, CHOICE_MODE_FROM_FORM, CHOICE_MODE_QUICK_CHOICE,
};
use std::collections::{BTreeMap, BTreeSet};

use crate::metadata_model::brace::{Brace, parse_row_strict, serialize_row};
use crate::restructure::caches::facts::ObjectFacts;
use crate::restructure::caches::order::{bucket_count, uuid_hash};

const TYPE_REF_CLASS: &str = "fc01b5df-97fe-449b-83d4-218a090e681e";
use ibcmd_restructure::service_cache::{
    HELP_PAGE_UUID, HELP_REF_TYPE_PROPERTY, HELP_REFERENCE_PROPERTY,
};

/// `{"S","v8config://v8cfgHelp/mdobject/id<uuid>/038b5c85-..."}`
fn help_reference(uuid: &str) -> Brace {
    Brace::List(vec![
        Brace::str("S"),
        Brace::str(format!(
            "v8config://v8cfgHelp/mdobject/id{uuid}/{HELP_PAGE_UUID}"
        )),
    ])
}

pub(crate) fn initial_ref_type_property(type_id: &str) -> (String, Brace) {
    (
        HELP_REF_TYPE_PROPERTY.to_owned(),
        Brace::List(vec![
            Brace::str("#"),
            Brace::atom(TYPE_REF_CLASS),
            Brace::atom(type_id),
        ]),
    )
}
fn ref_type_property(facts: &ObjectFacts) -> Result<(String, Brace)> {
    Ok(initial_ref_type_property(
        &facts.generated_type("Ref")?.type_id,
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub props: Vec<(String, Brace)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpProps {
    pub entries: Vec<Entry>,
}

impl HelpProps {
    pub fn parse(text: &[u8]) -> Result<Self> {
        let tree = parse_row_strict(text).context("c4629235 is not complete brace text")?;
        let outer = tree.as_list().context("c4629235 is not a list")?;
        let [zero, body] = outer else {
            bail!("c4629235 has {} elements, expected 2", outer.len());
        };
        if zero.as_atom() != Some("0") {
            bail!("c4629235 has version {zero:?}");
        }
        let body = body.as_list().context("c4629235 has no body")?;
        let (count, mut rest) = body.split_first().context("c4629235 body is empty")?;
        let count: usize = count
            .as_atom()
            .and_then(|count| count.parse().ok())
            .context("c4629235 has no entry count")?;
        ensure!(
            count <= rest.len() / 2,
            "c4629235 entry count exceeds the complete payload"
        );
        let mut entries = Vec::new();
        entries
            .try_reserve(count)
            .context("HelpProps entries allocation failed")?;
        for _ in 0..count {
            let [key, n, tail @ ..] = rest else {
                bail!("c4629235 ends inside an entry");
            };
            let n: usize = n
                .as_atom()
                .and_then(|n| n.parse().ok())
                .context("c4629235 entry has no property count")?;
            let fields = n
                .checked_mul(2)
                .filter(|fields| *fields <= tail.len())
                .context("c4629235 ends inside the properties of an entry")?;
            let props = tail[..fields]
                .chunks(2)
                .map(|pair| {
                    Ok((
                        pair[0]
                            .as_atom()
                            .context("c4629235 property id is not a token")?
                            .to_owned(),
                        pair[1].clone(),
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            entries.push(Entry {
                key: key
                    .as_atom()
                    .context("c4629235 key is not a token")?
                    .to_owned(),
                props,
            });
            rest = &tail[fields..];
        }
        if !rest.is_empty() {
            bail!("c4629235 has {} tokens after its entries", rest.len());
        }
        Ok(Self { entries })
    }

    pub fn render(&self) -> Vec<u8> {
        let mut body = vec![Brace::num(self.entries.len() as i64)];
        for entry in &self.entries {
            body.push(Brace::atom(&entry.key));
            body.push(Brace::num(entry.props.len() as i64));
            for (id, value) in &entry.props {
                body.push(Brace::atom(id));
                body.push(value.clone());
            }
        }
        serialize_row(&Brace::List(vec![Brace::atom("0"), Brace::List(body)]))
    }

    /// Subsequent native publication recalculates Catalog/Document Help
    /// URLs using the configuration's default language. The entry/key
    /// ordering and every unrelated property are preserved.
    pub fn reconcile_catalog_document_help(
        &mut self,
        desired: &BTreeMap<String, bool>,
    ) -> Result<bool> {
        let mut seen = BTreeSet::new();
        let mut changed = false;
        for entry in &mut self.entries {
            let Some(has_page) = desired.get(&entry.key.to_ascii_lowercase()) else {
                continue;
            };
            ensure!(
                seen.insert(entry.key.to_ascii_lowercase()),
                "duplicate HelpProps owner key"
            );
            let refs = entry
                .props
                .iter()
                .enumerate()
                .filter(|(_, (id, _))| id == HELP_REFERENCE_PROPERTY)
                .map(|(at, _)| at)
                .collect::<Vec<_>>();
            ensure!(refs.len() <= 1, "duplicate HelpProps page reference");
            if let Some(&at) = refs.first() {
                ensure!(
                    entry.props[at].1 == help_reference(&entry.key),
                    "unclassified HelpProps page reference for {}",
                    entry.key
                );
                if !has_page {
                    entry.props.remove(at);
                    changed = true;
                }
            } else if *has_page {
                let mut indexes = entry
                    .props
                    .iter()
                    .enumerate()
                    .filter(|(_, (id, _))| id == HELP_REF_TYPE_PROPERTY)
                    .map(|(at, _)| at);
                let at = indexes
                    .next()
                    .context("Catalog/Document HelpProps entry has no Ref-type property")?;
                ensure!(
                    indexes.next().is_none(),
                    "duplicate Catalog/Document HelpProps Ref-type property"
                );
                entry.props.insert(
                    at,
                    (
                        HELP_REFERENCE_PROPERTY.to_owned(),
                        help_reference(&entry.key),
                    ),
                );
                changed = true;
            }
        }
        ensure!(
            seen.len() == desired.len(),
            "Catalog/Document HelpProps owner missing"
        );
        Ok(changed)
    }

    /// Common form's native form-kind property. Its code is supplied by
    /// the shared metadata model; retained File references prove its role.
    pub fn common_form_entry(object: &str, form_type: i64) -> Entry {
        Entry {
            key: object.to_owned(),
            props: vec![(
                ibcmd_restructure::service_cache::COMMON_FORM_TYPE_PROPERTY.to_owned(),
                Brace::List(vec![Brace::str("N"), Brace::num(form_type)]),
            )],
        }
    }

    pub fn owned_form_entry(
        object: &str,
        role: ibcmd_restructure::service_cache::OwnedFormRole,
    ) -> Entry {
        use ibcmd_restructure::service_cache::{
            OWNED_FORM_REFERENCED_PROPERTY, OWNED_FORM_ROLE_PROPERTY,
        };
        Entry {
            key: object.to_owned(),
            props: vec![
                (
                    OWNED_FORM_REFERENCED_PROPERTY.to_owned(),
                    Brace::List(vec![Brace::str("B"), Brace::num(1)]),
                ),
                (
                    OWNED_FORM_ROLE_PROPERTY.to_owned(),
                    Brace::List(vec![Brace::str("N"), Brace::num(role.wire_code())]),
                ),
            ],
        }
    }

    /// The complete measured retained Form property entry. An unchanged
    /// default-language Help page may remain after its role is removed.
    pub(crate) fn retained_owned_form_entry(
        object: &str,
        role: Option<ibcmd_restructure::service_cache::OwnedFormRole>,
        has_help: bool,
    ) -> Option<Entry> {
        let mut props = Vec::new();
        if has_help {
            props.push((HELP_REFERENCE_PROPERTY.to_owned(), help_reference(object)));
        }
        if let Some(role) = role {
            props.extend(Self::owned_form_entry(object, role).props);
        }
        (!props.is_empty()).then(|| Entry {
            key: object.to_owned(),
            props,
        })
    }

    /// Report/DataProcessor do not define a reference type. Their cache
    /// instead contains the actual main and auxiliary form identities; the
    /// measured Report composition property is nil without a main schema.
    pub fn nonpersistent_entry(facts: &ObjectFacts) -> Result<Entry> {
        use ibcmd_restructure::service_cache::{
            NONPERSISTENT_FORM_PROPERTIES, REPORT_COMPOSITION_PROPERTY, REPORT_KIND,
        };
        let mut props = Vec::new();
        let mut reference = |key: &str, property: &str| -> Result<()> {
            let id = facts
                .slot(property)?
                .as_atom()
                .context("invalid owner reference")?;
            props.push((
                key.to_owned(),
                Brace::List(vec![
                    Brace::str("#"),
                    Brace::atom(TYPE_REF_CLASS),
                    Brace::atom(id),
                ]),
            ));
            Ok(())
        };
        for (key, property) in NONPERSISTENT_FORM_PROPERTIES {
            reference(key, property)?;
        }
        if facts.kind == REPORT_KIND {
            reference(REPORT_COMPOSITION_PROPERTY, "MainDataCompositionSchema")?;
        }
        Ok(Entry {
            key: facts.uuid.clone(),
            props,
        })
    }

    /// The entry of a catalog as the platform writes it, without property 24.
    pub fn catalog_entry(facts: &ObjectFacts, has_help: bool) -> Result<Entry> {
        let tagged = |tag: &str, value: i64| Brace::List(vec![Brace::str(tag), Brace::num(value)]);
        let mut props = vec![
            ("2".to_owned(), tagged("N", facts.number("EditType")?)),
            ("5".to_owned(), tagged("B", facts.number("Hierarchical")?)),
            ("6".to_owned(), tagged("N", facts.number("HierarchyType")?)),
            (
                "21".to_owned(),
                tagged("N", facts.number("SubordinationUse")?),
            ),
        ];
        let quick = match facts.number("QuickChoice")? {
            0 => false,
            1 => true,
            _ => bail!("invalid catalog QuickChoice flag"),
        };
        let effective_quick = match facts.number("ChoiceMode")? {
            CHOICE_MODE_FROM_FORM => false,
            CHOICE_MODE_QUICK_CHOICE => true,
            CHOICE_MODE_BOTH_WAYS => quick,
            _ => bail!("unrepresented catalog ChoiceMode contract"),
        };
        if effective_quick {
            props.push(("10".to_owned(), tagged("B", 1)));
        }
        if has_help {
            props.push((
                HELP_REFERENCE_PROPERTY.to_owned(),
                help_reference(&facts.uuid),
            ));
        }
        props.push(ref_type_property(facts)?);
        Ok(Entry {
            key: facts.uuid.clone(),
            props,
        })
    }

    /// Initial characteristic chart properties: edit mode, hierarchy, the
    /// optional quick-choice bit, and the generated reference type.
    pub fn characteristic_chart_entry(facts: &ObjectFacts) -> Result<Entry> {
        let tagged = |tag: &str, value: i64| Brace::List(vec![Brace::str(tag), Brace::num(value)]);
        let mut props = vec![
            ("2".to_owned(), tagged("N", facts.number("EditType")?)),
            ("5".to_owned(), tagged("B", facts.number("Hierarchical")?)),
        ];
        if facts.number("QuickChoice")? == 1 {
            props.push(("10".to_owned(), tagged("B", 1)));
        }
        props.push(ref_type_property(facts)?);
        Ok(Entry {
            key: facts.uuid.clone(),
            props,
        })
    }

    /// Account charts expose the quick-choice property only when enabled,
    /// followed by the actual generated reference identity.
    pub fn account_chart_entry(facts: &ObjectFacts) -> Result<Entry> {
        let mut props = Vec::new();
        match facts.number("QuickChoice")? {
            0 => {}
            1 => props.push((
                "10".into(),
                Brace::List(vec![Brace::str("B"), Brace::num(1)]),
            )),
            _ => bail!("invalid account chart QuickChoice flag"),
        }
        props.push(ref_type_property(facts)?);
        Ok(Entry {
            key: facts.uuid.clone(),
            props,
        })
    }

    /// The entry of a document as the platform writes it, without property 24: `19` the `Posting`
    /// code, `20` the `RealTimePosting` code, `0` the help reference, `3` the `Ref` type
    /// (measured on all 25 documents of the БСП corpus).
    pub fn document_entry(facts: &ObjectFacts, has_help: bool) -> Result<Entry> {
        let tagged = |tag: &str, value: i64| Brace::List(vec![Brace::str(tag), Brace::num(value)]);
        let mut props = vec![
            ("19".to_owned(), tagged("N", facts.number("Posting")?)),
            (
                "20".to_owned(),
                tagged("N", facts.number("RealTimePosting")?),
            ),
        ];
        if has_help {
            props.push((
                HELP_REFERENCE_PROPERTY.to_owned(),
                help_reference(&facts.uuid),
            ));
        }
        props.push(ref_type_property(facts)?);
        Ok(Entry {
            key: facts.uuid.clone(),
            props,
        })
    }

    /// Physical exchange plan owners expose Ref first, then optional quick
    /// choice and the editor type; measured on both complete Coverage cohorts.
    pub fn exchange_plan_entry(facts: &ObjectFacts) -> Result<Entry> {
        let mut props = vec![ref_type_property(facts)?];
        let quick = facts.number("QuickChoice")?;
        anyhow::ensure!(
            quick == 0 || quick == 1,
            "invalid exchange plan quick-choice flag"
        );
        if quick == 1 {
            props.push((
                "10".to_owned(),
                Brace::List(vec![Brace::str("B"), Brace::num(1)]),
            ));
        }
        props.push((
            "2".to_owned(),
            Brace::List(vec![Brace::str("N"), Brace::num(facts.number("EditType")?)]),
        ));
        Ok(Entry {
            key: facts.uuid.clone(),
            props,
        })
    }

    /// Native enum entries without an owned help body: the QuickChoice
    /// flag contributes property 10 only when enabled, followed by Ref.
    /// Measured on the complete public Coverage enum family on both profiles.
    pub fn enum_entry(facts: &ObjectFacts) -> Result<Entry> {
        anyhow::ensure!(
            facts.kind == ibcmd_restructure::service_cache::ENUM_KIND,
            "not an enum descriptor"
        );
        let mut props = Vec::new();
        match facts.number("QuickChoice")? {
            0 => {}
            1 => props.push((
                "10".into(),
                Brace::List(vec![Brace::str("B"), Brace::num(1)]),
            )),
            _ => bail!("invalid enum QuickChoice flag"),
        }
        props.push(ref_type_property(facts)?);
        Ok(Entry {
            key: facts.uuid.clone(),
            props,
        })
    }

    /// Native calculation charts publish only the Ref property here, even
    /// when QuickChoice is enabled. Do not reuse the enum quick-choice row.
    pub fn calculation_chart_entry(facts: &ObjectFacts) -> Result<Entry> {
        anyhow::ensure!(
            facts.kind == ibcmd_restructure::schema::calculation_layout::CHART_KIND,
            "not a calculation chart descriptor"
        );
        Ok(Entry {
            key: facts.uuid.clone(),
            props: vec![ref_type_property(facts)?],
        })
    }

    /// Adds an entry where the table puts a key inserted **last**: before the first entry of its
    /// bucket (4096 buckets and up, see [`bucket_count`]), or at the end. Not byte-exact against the
    /// platform, whose order depends on the whole insertion history (see the module docs).
    pub fn add_entry_approximately(&mut self, entry: Entry) -> Result<()> {
        if self.entries.iter().any(|other| other.key == entry.key) {
            bail!("c4629235 has an entry for {} already", entry.key);
        }
        let mask = (bucket_count(self.entries.len() + 1) - 1) as u32;
        let bucket = uuid_hash(&entry.key)? & mask;
        let mut at = self.entries.len();
        for (index, other) in self.entries.iter().enumerate() {
            if uuid_hash(&other.key)? & mask == bucket {
                at = index;
                break;
            }
        }
        self.entries.insert(at, entry);
        Ok(())
    }
}

#[cfg(test)]
mod page_tests {
    use super::*;

    #[test]
    fn default_language_reference_is_removed_and_restored_at_native_position() {
        let key = uuid::Uuid::from_u128(17).to_string();
        let other = uuid::Uuid::from_u128(18).to_string();
        let before = HelpProps {
            entries: vec![
                Entry {
                    key: key.clone(),
                    props: vec![
                        (
                            "2".into(),
                            Brace::list(vec![Brace::str("N"), Brace::num(1)]),
                        ),
                        (HELP_REFERENCE_PROPERTY.into(), help_reference(&key)),
                        initial_ref_type_property(&other),
                        ("24".into(), Brace::list(vec![Brace::num(0)])),
                    ],
                },
                Entry {
                    key: other.clone(),
                    props: vec![initial_ref_type_property(&key)],
                },
            ],
        };
        let mut value = before.clone();
        assert!(
            value
                .reconcile_catalog_document_help(&BTreeMap::from([(key.clone(), false)]))
                .unwrap()
        );
        assert_eq!(
            value.entries[0].props,
            vec![
                before.entries[0].props[0].clone(),
                before.entries[0].props[2].clone(),
                before.entries[0].props[3].clone()
            ]
        );
        assert_eq!(value.entries[1], before.entries[1]);
        assert!(
            !value
                .reconcile_catalog_document_help(&BTreeMap::from([(key.clone(), false)]))
                .unwrap()
        );
        assert!(
            value
                .reconcile_catalog_document_help(&BTreeMap::from([(key.clone(), true)]))
                .unwrap()
        );
        assert_eq!(value, before);
        assert_eq!(HelpProps::parse(&value.render()).unwrap(), before);
        assert!(
            value
                .reconcile_catalog_document_help(&BTreeMap::from([(
                    uuid::Uuid::from_u128(19).to_string(),
                    true
                )]))
                .is_err()
        );
    }
}
