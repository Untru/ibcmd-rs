//! Framing of separately stored Catalog/Document form descriptors.
//!
//! The corresponding writer is metadata_model::common::{Form, FormRecord}.
//! This owner checks complete record boundaries before a model decoder reads
//! semantic enum values; it never supplies defaults for a damaged record.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};

use super::{Coll, layout};
use crate::brace::{Brace, NIL_UUID};

pub struct OwnedForms {
    pub class: &'static str,
    pub identities: Vec<String>,
}

/// Direct owner collections, rather than a recursive UUID-pattern search.
pub(crate) fn owner_collections<'a>(
    kind: &str,
    row: &'a Brace,
) -> Result<Vec<(&'static str, Coll, &'a [Brace])>> {
    const VERSION: usize = 0;
    const OWNER: usize = 1;
    const COUNT: usize = 2;
    const COLLECTIONS: usize = 3;
    const CLASS: usize = 0;
    const MEMBER_COUNT: usize = 1;
    const MEMBERS: usize = 2;
    let schema = layout(kind).context("unknown form owner schema")?;
    let fields = row
        .as_list()
        .context("form owner is not a descriptor list")?;
    ensure!(
        fields.get(VERSION).and_then(Brace::as_atom) == Some("1")
            && fields.get(OWNER).and_then(Brace::as_list).is_some(),
        "invalid form owner envelope"
    );
    let count = fields
        .get(COUNT)
        .and_then(Brace::as_atom)
        .and_then(|n| n.parse::<usize>().ok())
        .context("form owner has no collection count")?;
    ensure!(
        count.checked_add(COLLECTIONS) == Some(fields.len()),
        "form owner collection count differs"
    );
    let mut classes = BTreeSet::new();
    let mut result = Vec::new();
    for collection in &fields[COLLECTIONS..] {
        let values = collection
            .as_list()
            .context("owner collection is not a list")?;
        let class = values
            .get(CLASS)
            .and_then(Brace::as_atom)
            .context("owner collection has no class")?;
        ensure!(
            classes.insert(class.to_ascii_lowercase()),
            "owner collection class is duplicated"
        );
        let (class, content) = schema
            .collections
            .iter()
            .find(|(known, _)| class.eq_ignore_ascii_case(known))
            .context("owner collection class is unknown")?;
        let count = values
            .get(MEMBER_COUNT)
            .and_then(Brace::as_atom)
            .and_then(|n| n.parse::<usize>().ok())
            .context("owner collection has no member count")?;
        ensure!(
            count.checked_add(MEMBERS) == Some(values.len()),
            "owner collection member count differs"
        );
        result.push((*class, *content, &values[MEMBERS..]));
    }
    Ok(result)
}

/// Validate the complete direct collection framing, including the one
/// schema-declared child collection of each tabular section. Unlike tolerant
/// export readers, first publication must not ignore extra or missing data.
pub fn validate_complete_member_collections(kind: &str, row: &Brace) -> Result<()> {
    let collections = owner_collections(kind, row)?;
    let schema = layout(kind).context("unknown member owner schema")?;
    ensure!(
        collections.len() == schema.collections.len(),
        "owner is missing a declared collection"
    );
    for (_, collection, members) in collections {
        let Coll::TabularSections {
            attribute_class, ..
        } = collection
        else {
            continue;
        };
        for member in members {
            let Some([wrapper, count, attrs]) = member.as_list() else {
                anyhow::bail!("invalid tabular section collection envelope");
            };
            ensure!(
                wrapper.as_list().is_some()
                    && count.as_atom().and_then(|atom| atom.parse::<usize>().ok()) == Some(1),
                "tabular section must declare its one attribute collection"
            );
            let attrs = attrs
                .as_list()
                .context("tabular section attribute collection is not a list")?;
            let [class, count, entries @ ..] = attrs else {
                anyhow::bail!("tabular section attribute collection has no header");
            };
            ensure!(
                class
                    .as_atom()
                    .is_some_and(|class| class.eq_ignore_ascii_case(attribute_class))
                    && count.as_atom().and_then(|atom| atom.parse::<usize>().ok())
                        == Some(entries.len()),
                "tabular section attribute class or count differs from its payload"
            );
        }
    }
    Ok(())
}

pub fn owned_forms(kind: &str, row: &Brace) -> Result<OwnedForms> {
    let collections = owner_collections(kind, row)?;
    let (class, _, values) = collections
        .into_iter()
        .find(|(_, content, _)| matches!(content, Coll::Forms))
        .context("owner schema has no Forms collection")?;
    let mut seen = BTreeSet::new();
    let identities = values
        .iter()
        .map(|value| {
            let uuid = value
                .as_atom()
                .context("owned form identity is not an atom")?;
            ensure!(
                ibcmd_1c_text::is_uuid_like_ascii(uuid.as_bytes())
                    && !uuid.eq_ignore_ascii_case(NIL_UUID),
                "owned form identity is invalid"
            );
            let uuid = uuid.to_ascii_lowercase();
            ensure!(
                seen.insert(uuid.clone()),
                "owned form identity is duplicated"
            );
            Ok(uuid)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(OwnedForms { class, identities })
}

/// The inline owner-command collection, with its complete schema framing.
/// Consumers must separately prove every record before consuming this
/// collection from a physical creation plan.
pub fn owned_command_members<'a>(
    kind: &str,
    row: &'a Brace,
) -> Result<(&'static str, &'a [Brace])> {
    let collection = owner_collections(kind, row)?
        .into_iter()
        .find(|(_, content, _)| matches!(content, Coll::Commands(_)));
    let (class, _, members) = collection.context("owner schema has no Commands collection")?;
    Ok((class, members))
}

/// Complete versioned wrapper used by Catalog and Document. The exported
/// form decoder retains its tolerant API for other historical owner kinds.
pub struct OwnedFormRecord<'a> {
    pub interface_compatibility_mode: Option<&'a Brace>,
    pub header: &'a Brace,
    pub extended_presentation: Option<&'a Brace>,
}

pub fn owned_form_record(row: &Brace) -> Result<OwnedFormRecord<'_>> {
    owned_form_record_for(row, false)
}

/// Owner-specific outer form descriptor envelopes.
#[derive(Clone, Copy)]
pub enum OwnedFormEnvelope {
    Versioned,
    Presentation,
    Direct,
}

/// Validate the exact presentation-bearing envelope of a Report or
/// DataProcessor form rather than treating it as a physical-owner form.
pub fn owned_form_record_for(row: &Brace, with_presentation: bool) -> Result<OwnedFormRecord<'_>> {
    owned_form_record_with_envelope(
        row,
        if with_presentation {
            OwnedFormEnvelope::Presentation
        } else {
            OwnedFormEnvelope::Versioned
        },
    )
}
pub fn owned_form_record_with_envelope(
    row: &Brace,
    envelope: OwnedFormEnvelope,
) -> Result<OwnedFormRecord<'_>> {
    const VERSION: usize = 0;
    const PAYLOAD: usize = 1;
    const TAIL: usize = 2;
    const RECORD: usize = 1;
    const RECORD_HEADER: usize = 1;
    const PURPOSES: usize = 4;
    const PURPOSE_COUNT: usize = 0;
    const PURPOSE_VALUES: usize = 1;
    const INTERFACE_MODE: usize = 5;
    let root = row
        .as_list()
        .context("owned form descriptor is not a list")?;
    ensure!(
        root.len() == 3
            && root[VERSION].as_atom() == Some("1")
            && root[TAIL].as_atom() == Some("0"),
        "invalid owned form descriptor envelope"
    );
    let outer = root[PAYLOAD]
        .as_list()
        .context("owned form has no versioned wrapper")?;
    let with_presentation = matches!(envelope, OwnedFormEnvelope::Presentation);
    let wrapper = if with_presentation {
        ensure!(
            outer.len() == 2 && outer[VERSION].as_atom() == Some("1"),
            "unsupported nonpersistent form wrapper"
        );
        let inner = outer[PAYLOAD]
            .as_list()
            .context("nonpersistent form wrapper has no payload")?;
        ensure!(
            inner.len() == 3 && inner[VERSION].as_atom() == Some("0"),
            "nonpersistent form wrapper length differs"
        );
        let presentation = inner[TAIL]
            .as_list()
            .context("nonpersistent form presentation is not a record")?;
        let (count, pairs) = presentation
            .split_first()
            .context("nonpersistent form presentation is empty")?;
        let count = count
            .as_atom()
            .and_then(|count| count.parse::<usize>().ok())
            .context("nonpersistent form presentation count is invalid")?;
        ensure!(
            count.checked_mul(2) == Some(pairs.len())
                && pairs.iter().all(|item| item.as_str().is_some()),
            "nonpersistent form presentation inventory differs"
        );
        inner
    } else {
        outer
    };
    let record = if matches!(envelope, OwnedFormEnvelope::Direct) {
        outer
    } else {
        ensure!(
            wrapper.len() == if with_presentation { 3 } else { 2 }
                && wrapper[VERSION].as_atom() == Some("0"),
            "unsupported owned form wrapper"
        );
        wrapper[RECORD]
            .as_list()
            .context("owned form has no record")?
    };
    let expected = match record.first().and_then(Brace::as_atom) {
        Some("13") => 5,
        Some("14") => 6,
        _ => anyhow::bail!("unknown owned form record revision"),
    };
    ensure!(record.len() == expected, "owned form record length differs");
    validate_header(&record[RECORD_HEADER])?;
    let purposes = record[PURPOSES]
        .as_list()
        .context("owned form purposes are not a list")?;
    let count = purposes
        .get(PURPOSE_COUNT)
        .and_then(Brace::as_atom)
        .and_then(|n| n.parse::<usize>().ok())
        .context("owned form purposes have no count")?;
    ensure!(
        count.checked_add(PURPOSE_VALUES) == Some(purposes.len()),
        "owned form purposes count differs"
    );
    for purpose in &purposes[PURPOSE_VALUES..] {
        let values = purpose
            .as_list()
            .context("owned form purpose is not a record")?;
        ensure!(values.len() == 3, "owned form purpose length differs");
    }
    Ok(OwnedFormRecord {
        interface_compatibility_mode: record.get(INTERFACE_MODE),
        header: &record[RECORD_HEADER],
        extended_presentation: with_presentation.then(|| &wrapper[TAIL]),
    })
}

pub(crate) fn validate_header(node: &Brace) -> Result<()> {
    const VERSION: usize = 0;
    const IDENTITY: usize = 1;
    const NAME: usize = 2;
    const SYNONYM: usize = 3;
    const COMMENT: usize = 4;
    const RESERVED: [usize; 3] = [5, 6, 8];
    const NIL: usize = 7;
    const ID_UUID: usize = 2;
    let fields = node.as_list().context("owned form header is not a list")?;
    ensure!(
        fields.len() == 9 && fields[VERSION].as_atom() == Some("3"),
        "unknown owned form header"
    );
    let identity = fields[IDENTITY]
        .as_list()
        .context("owned form header identity is not a list")?;
    ensure!(
        identity.len() == 3
            && identity[VERSION].as_atom() == Some("1")
            && identity[IDENTITY].as_atom() == Some("0"),
        "unknown owned form identity envelope"
    );
    let uuid = identity[ID_UUID]
        .as_atom()
        .context("owned form UUID is not an atom")?;
    ensure!(
        ibcmd_1c_text::is_uuid_like_ascii(uuid.as_bytes()) && !uuid.eq_ignore_ascii_case(NIL_UUID),
        "invalid owned form header UUID"
    );
    ensure!(
        fields[NAME].as_str().is_some_and(|name| !name.is_empty())
            && fields[COMMENT].as_str().is_some(),
        "owned form header text is invalid"
    );
    ensure!(
        fields[SYNONYM].as_list().is_some(),
        "owned form synonym is not a record"
    );
    ensure!(
        RESERVED
            .iter()
            .all(|slot| fields[*slot].as_atom() == Some("0"))
            && fields[NIL].as_atom() == Some(NIL_UUID),
        "owned form header has unknown reserved values"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(modern: bool) -> Brace {
        let header = Brace::List(vec![
            Brace::num(3),
            Brace::List(vec![
                Brace::num(1),
                Brace::num(0),
                Brace::atom("11111111-1111-4111-8111-111111111111"),
            ]),
            Brace::str("ManagedProbe"),
            Brace::List(vec![Brace::num(0)]),
            Brace::str(""),
            Brace::num(0),
            Brace::num(0),
            Brace::atom(NIL_UUID),
            Brace::num(0),
        ]);
        let mut record = vec![
            Brace::num(if modern { 14 } else { 13 }),
            header,
            Brace::num(0),
            Brace::num(1),
            Brace::List(vec![Brace::num(0)]),
        ];
        if modern {
            record.push(Brace::num(0));
        }
        Brace::List(vec![
            Brace::num(1),
            Brace::List(vec![Brace::num(0), Brace::List(record)]),
            Brace::num(0),
        ])
    }
    fn record_mut(row: &mut Brace) -> &mut Vec<Brace> {
        let Brace::List(root) = row else {
            unreachable!()
        };
        let Brace::List(wrapper) = &mut root[1] else {
            unreachable!()
        };
        let Brace::List(record) = &mut wrapper[1] else {
            unreachable!()
        };
        record
    }
    #[test]
    fn owned_form_wrapper_and_revision_boundaries_are_complete() {
        for modern in [false, true] {
            let original = row(modern);
            assert_eq!(
                owned_form_record(&original)
                    .unwrap()
                    .interface_compatibility_mode
                    .is_some(),
                modern
            );
            let mut bad = original.clone();
            record_mut(&mut bad).push(Brace::num(0));
            assert!(owned_form_record(&bad).is_err());
            let mut bad = original.clone();
            record_mut(&mut bad).pop();
            assert!(owned_form_record(&bad).is_err());
            let mut bad = original.clone();
            record_mut(&mut bad)[4] = Brace::List(vec![Brace::atom(u64::MAX.to_string())]);
            assert!(owned_form_record(&bad).is_err());
            let mut bad = original.clone();
            record_mut(&mut bad)[4] =
                Brace::List(vec![Brace::num(1), Brace::List(vec![Brace::str("#")])]);
            assert!(owned_form_record(&bad).is_err());
            let mut bad = original.clone();
            let Brace::List(header) = &mut record_mut(&mut bad)[1] else {
                unreachable!()
            };
            header[5] = Brace::num(999);
            assert!(owned_form_record(&bad).is_err());
            let mut bad = original;
            let Brace::List(root) = &mut bad else {
                unreachable!()
            };
            root[2] = Brace::num(999);
            assert!(owned_form_record(&bad).is_err());
        }
    }
    #[test]
    fn direct_owned_collections_use_the_family_schema_and_exact_counts() {
        for kind in ["Catalog", "Document"] {
            let schema = layout(kind).unwrap();
            let form_class = schema
                .collections
                .iter()
                .find_map(|(class, content)| matches!(content, Coll::Forms).then_some(*class))
                .unwrap();
            let mut values = vec![
                Brace::num(1),
                Brace::List(vec![]),
                Brace::num(1),
                Brace::List(vec![
                    Brace::atom(form_class),
                    Brace::num(1),
                    Brace::atom("11111111-1111-4111-8111-111111111111"),
                ]),
            ];
            let collection = owned_forms(kind, &Brace::List(values.clone())).unwrap();
            assert_eq!(collection.class, form_class);
            assert_eq!(collection.identities.len(), 1);
            values[2] = Brace::num(2);
            assert!(owned_forms(kind, &Brace::List(values.clone())).is_err());
            values[2] = Brace::num(1);
            let Brace::List(forms) = &mut values[3] else {
                unreachable!()
            };
            forms[1] = Brace::num(2);
            assert!(owned_forms(kind, &Brace::List(values)).is_err());
        }
    }
}
