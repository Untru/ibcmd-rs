//! Exact collection ownership for first publication of inline reference members.

use std::collections::BTreeSet;

use anyhow::{Context, Result, bail, ensure};

use super::{AttributeWrapper, Coll, Layout};
use crate::brace::{Brace, NIL_UUID};

fn count(value: &Brace) -> Result<usize> {
    value
        .as_atom()
        .and_then(|value| value.parse().ok())
        .context("invalid member collection count")
}

fn collection(row: &Brace) -> Result<(&str, &[Brace])> {
    let Some([class, declared, items @ ..]) = row.as_list() else {
        bail!("invalid member collection envelope");
    };
    ensure!(
        count(declared)? == items.len(),
        "member collection count mismatch"
    );
    Ok((
        class.as_atom().context("member collection has no class")?,
        items,
    ))
}

impl Layout {
    /// Admit only the complete declared collection set, with inline
    /// attributes and tabular sections. Forms and other owned descriptors
    /// remain a separate first-publication cohort.
    pub fn validate_initial_members(&self, row: &Brace, modern: bool) -> Result<()> {
        let Some([version, _, declared, collections @ ..]) = row.as_list() else {
            bail!("invalid reference descriptor envelope");
        };
        ensure!(
            version.as_atom() == Some("1") && count(declared)? == collections.len(),
            "reference descriptor collection count mismatch"
        );
        let mut seen = BTreeSet::new();
        for row in collections {
            let (class, items) = collection(row)?;
            ensure!(seen.insert(class), "duplicate member collection class");
            let (_, content) = self
                .collections
                .iter()
                .find(|(known, _)| *known == class)
                .context("unknown member collection class")?;
            match *content {
                Coll::Children("Attribute", wrappers) => {
                    let wrapper = if modern {
                        wrappers.modern
                    } else {
                        wrappers.old
                    };
                    for item in items {
                        wrapper.validate_initial_item(item)?;
                    }
                }
                Coll::TabularSections {
                    wrapper,
                    attribute_class,
                    attribute,
                } => {
                    let wrapper = if modern { wrapper.modern } else { wrapper.old };
                    for item in items {
                        let Some([envelope, arity, attributes]) = item.as_list() else {
                            bail!("invalid tabular section envelope");
                        };
                        ensure!(
                            count(arity)? == 1,
                            "unknown tabular section collection count"
                        );
                        let wrapped = envelope
                            .as_list()
                            .context("tabular section has no wrapper")?;
                        wrapper.line_number_length(wrapped)?;
                        let (class, attributes) = collection(attributes)?;
                        ensure!(
                            class == attribute_class,
                            "unknown section attribute collection"
                        );
                        for item in attributes {
                            attribute.validate_initial_item(item)?;
                        }
                    }
                }
                _ => ensure!(
                    items.is_empty(),
                    "nested metadata outside declared inline first-application scope"
                ),
            }
        }
        ensure!(
            seen.len() == self.collections.len(),
            "reference descriptor omits a declared collection"
        );
        Ok(())
    }
}

impl AttributeWrapper {
    fn validate_initial_item(self, item: &Brace) -> Result<()> {
        let Some([record, adoption]) = item.as_list() else {
            bail!("invalid attribute item envelope");
        };
        ensure!(count(adoption)? == 0, "unadmitted attribute adoption state");
        let record = record.as_list().context("attribute has no record")?;
        let (version, length, modern_tail) = match self {
            Self::Plain(v) => (v, 5, false),
            Self::PlainModern(v) => (v, 7, true),
            Self::Hierarchical(v) => (v, 6, false),
            Self::HierarchicalModern(v) => (v, 8, true),
            Self::TabularSection => (8, 5, false),
            _ => bail!("unadmitted first-publication attribute wrapper"),
        };
        ensure!(
            record.len() == length
                && record
                    .first()
                    .and_then(Brace::as_atom)
                    .and_then(|value| value.parse().ok())
                    == Some(version),
            "unknown attribute record envelope"
        );
        if modern_tail {
            let [zero, tail] = &record[length - 2..] else {
                unreachable!()
            };
            let Some([one, identity]) = tail.as_list() else {
                bail!("unknown modern attribute record tail");
            };
            ensure!(
                count(zero)? == 0 && count(one)? == 1 && identity.as_atom() == Some(NIL_UUID),
                "unadmitted modern attribute record tail"
            );
        }
        Ok(())
    }
}
