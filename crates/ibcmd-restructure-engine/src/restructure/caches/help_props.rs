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
//! | 10 | `{"B",1}` | on first publication, only when the choice mode enables quick choice |
//! | 0 | `{"S","v8config://v8cfgHelp/mdobject/id<uuid>/038b5c85-fb1c-4082-9c4c-e69f8928bf3a"}` | only when the object has a help page (a `Config` row `<uuid>.1`) |
//! | 3 | `{"#",fc01b5df-97fe-449b-83d4-218a090e681e,<Ref TypeId>}` | the `Ref` generated type |
//! | 24 | `{"#",9cd510d6-...,{0,N,{"#",157fa490-...,{1,<set>}}...}}` | the type sets that mention the object; an object nothing refers to has none |
//!
//! **Order.** The entries are in the iteration order of the map. The planner
//! reconstructs the insertion order and the nil entry's aggregates from the
//! metadata registry and type binding properties. For unclassified cases,
//! [`HelpProps::add_entry_approximately`] retains the previous last-inserted
//! placement. The platform rewrites the row at the next structural apply.

use anyhow::{Context, Result, bail};

use crate::metadata_model::brace::{Brace, parse_row, serialize_row};
use crate::restructure::caches::facts::ObjectFacts;
use crate::restructure::caches::order::{bucket_count, uuid_hash};

const TYPE_REF_CLASS: &str = "fc01b5df-97fe-449b-83d4-218a090e681e";
use ibcmd_restructure::service_cache::HELP_PAGE_UUID;

/// `{"S","v8config://v8cfgHelp/mdobject/id<uuid>/038b5c85-..."}`
fn help_reference(uuid: &str) -> Brace {
    Brace::List(vec![
        Brace::str("S"),
        Brace::str(format!(
            "v8config://v8cfgHelp/mdobject/id{uuid}/{HELP_PAGE_UUID}"
        )),
    ])
}

fn ref_type_property(facts: &ObjectFacts) -> Result<(String, Brace)> {
    Ok(initial_ref_type_property(
        &facts.generated_type("Ref")?.type_id,
    ))
}

pub(crate) fn initial_ref_type_property(type_id: &str) -> (String, Brace) {
    (
        "3".to_owned(),
        Brace::List(vec![
            Brace::str("#"),
            Brace::atom(TYPE_REF_CLASS),
            Brace::atom(type_id),
        ]),
    )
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

    /// Update the one measured property of a retained Report's HelpProps
    /// entry, after binding the original value to its complete descriptor.
    pub fn replace_report_main_schema(
        &mut self,
        owner: &str,
        before: &str,
        after: &str,
    ) -> Result<()> {
        const REPORT_COMPOSITION_PROPERTY: &str = "9";
        let reference = |id: &str| {
            Brace::List(vec![
                Brace::str("#"),
                Brace::atom(TYPE_REF_CLASS),
                Brace::atom(id),
            ])
        };
        let mut entries = self
            .entries
            .iter_mut()
            .filter(|entry| entry.key.eq_ignore_ascii_case(owner));
        let entry = entries.next().context("Report HelpProps owner missing")?;
        anyhow::ensure!(
            entry.key == owner && entries.next().is_none(),
            "ambiguous Report HelpProps owner"
        );
        let mut values = entry
            .props
            .iter_mut()
            .filter(|(id, _)| id == REPORT_COMPOSITION_PROPERTY);
        let (_, value) = values
            .next()
            .context("Report HelpProps reference missing")?;
        anyhow::ensure!(
            values.next().is_none() && *value == reference(before),
            "Report HelpProps reference differs from the active descriptor"
        );
        *value = reference(after);
        Ok(())
    }

    pub fn parse(text: &[u8]) -> Result<Self> {
        let tree = parse_row(text).context("c4629235 is not brace text")?;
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
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let [key, n, tail @ ..] = rest else {
                bail!("c4629235 ends inside an entry");
            };
            let n: usize = n
                .as_atom()
                .and_then(|n| n.parse().ok())
                .context("c4629235 entry has no property count")?;
            if tail.len() < 2 * n {
                bail!("c4629235 ends inside the properties of an entry");
            }
            let props = tail[..2 * n]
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
            rest = &tail[2 * n..];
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

    /// The entry of a catalog as the platform writes it, without property 24.
    pub fn common_form_entry(object: &str, form_type: i64) -> Entry {
        Entry {
            key: object.to_owned(),
            props: vec![(
                ibcmd_restructure::service_cache::COMMON_FORM_TYPE_PROPERTY.to_owned(),
                Brace::List(vec![Brace::str("N"), Brace::num(form_type)]),
            )],
        }
    }

    pub fn catalog_entry(facts: &ObjectFacts, has_help: bool) -> Result<Entry> {
        Self::catalog_properties(facts, has_help, facts.number("QuickChoice")? == 1)
    }

    /// A first publication resolves the mode before recording quick choice.
    /// The boolean selects the default only when both modes are available.
    pub(crate) fn initial_catalog_entry(facts: &ObjectFacts, has_help: bool) -> Result<Entry> {
        use ibcmd_restructure::descriptor::{
            CHOICE_MODE_BOTH_WAYS, CHOICE_MODE_FROM_FORM, CHOICE_MODE_QUICK_CHOICE,
        };
        let quick = match facts.number("QuickChoice")? {
            0 => false,
            1 => true,
            _ => bail!("invalid catalog QuickChoice flag"),
        };
        let enabled = match facts.number("ChoiceMode")? {
            CHOICE_MODE_FROM_FORM => false,
            CHOICE_MODE_QUICK_CHOICE => true,
            CHOICE_MODE_BOTH_WAYS => quick,
            _ => bail!("unrepresented catalog ChoiceMode"),
        };
        Self::catalog_properties(facts, has_help, enabled)
    }

    fn catalog_properties(
        facts: &ObjectFacts,
        has_help: bool,
        quick_choice: bool,
    ) -> Result<Entry> {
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
        if quick_choice {
            props.push(("10".to_owned(), tagged("B", 1)));
        }
        if has_help {
            props.push(("0".to_owned(), help_reference(&facts.uuid)));
        }
        props.push(ref_type_property(facts)?);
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
                ibcmd_restructure::service_cache::ENUM_QUICK_CHOICE_PROPERTY.into(),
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

    /// Calculation charts carry only the Ref property even with QuickChoice.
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
            props.push(("0".to_owned(), help_reference(&facts.uuid)));
        }
        props.push(ref_type_property(facts)?);
        Ok(Entry {
            key: facts.uuid.clone(),
            props,
        })
    }

    /// Ref, optional QuickChoice, then EditType for a first ExchangePlan.
    pub fn exchange_plan_entry(facts: &ObjectFacts) -> Result<Entry> {
        let mut props = vec![ref_type_property(facts)?];
        match facts.number("QuickChoice")? {
            0 => {}
            1 => props.push((
                "10".into(),
                Brace::List(vec![Brace::str("B"), Brace::num(1)]),
            )),
            _ => bail!("invalid exchange plan quick-choice flag"),
        }
        props.push((
            "2".into(),
            Brace::List(vec![Brace::str("N"), Brace::num(facts.number("EditType")?)]),
        ));
        Ok(Entry {
            key: facts.uuid.clone(),
            props,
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
