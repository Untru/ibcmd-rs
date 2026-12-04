//! Merge newly borrowed field records into a stored extension descriptor.
//!
//! This only compiles the proposal. It does not make the descriptor eligible
//! for staging or prove that the referenced fields exist in the active base.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

use crate::metadata_model::brace::{Brace, parse_row, serialize_row};
use crate::metadata_model::registers::IR_RESOURCES;
use crate::metadata_model::xml::Element;
use crate::metadata_model::{DescriptorContext, brace::NIL_UUID};
use crate::module_blob::{deflate_raw, inflate_raw};
use ibcmd_restructure_engine::restructure::caches::members::{
    DOCUMENT_ATTRIBUTES, attribute_member,
};

pub(crate) struct BorrowedFields {
    class: &'static str,
    order: Vec<String>,
    added: BTreeSet<String>,
}

impl BorrowedFields {
    pub(crate) fn identify(
        object: &Element,
        before: &BTreeSet<String>,
        after: &BTreeSet<String>,
    ) -> Result<Option<Self>> {
        let (tag, class) = match object.name.as_str() {
            "Document" => ("Attribute", DOCUMENT_ATTRIBUTES),
            "InformationRegister" => ("Resource", IR_RESOURCES),
            _ => return Ok(None),
        };
        let Some(children) = object.child("ChildObjects") else {
            return Ok(None);
        };
        let added: BTreeSet<_> = after.difference(before).cloned().collect();
        if added.is_empty() || !before.is_subset(after) {
            return Ok(None);
        }

        let mut order = Vec::new();
        let mut seen = BTreeSet::new();
        let mut borrowed = BTreeSet::new();
        for child in children.children_named(tag) {
            let identity = child.attr("uuid").context("borrowed field has no uuid")?;
            let id = uuid::Uuid::parse_str(identity)?.to_string();
            ensure!(seen.insert(id.clone()), "duplicate field identity {id}");
            if added.contains(&id) {
                let properties = child
                    .child("Properties")
                    .context("borrowed field has no Properties")?;
                if properties.child_text("ObjectBelonging") != Some("Adopted") {
                    return Ok(None);
                }
                let base = properties
                    .child_text("ExtendedConfigurationObject")
                    .context("borrowed field has no base identity")?;
                let base = uuid::Uuid::parse_str(base)?.to_string();
                ensure!(
                    base != NIL_UUID && base != id,
                    "borrowed field has an invalid base identity"
                );
                ensure!(
                    borrowed.insert(base),
                    "duplicate base identity for new borrowed fields"
                );
            }
            order.push(id);
        }
        Ok(added.is_subset(&seen).then_some(Self {
            class,
            order,
            added,
        }))
    }

    pub(crate) fn compile(
        &self,
        kind: &str,
        path: &Path,
        xml: &[u8],
        context: &DescriptorContext,
        packed: &[u8],
    ) -> Result<Vec<u8>> {
        let compiled = super::build::compile_descriptor(kind, path, xml, context)?;
        let mut donor = parse_row(&compiled)?;
        let mut stored = parse_row(&inflate_raw(packed)?)?;
        let destination = collection(&mut stored, self.class)?;
        let retained_order = self.order.iter().filter(|id| !self.added.contains(*id));
        let before_order = destination
            .iter()
            .skip(2)
            .map(attribute_member)
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            before_order
                .iter()
                .map(|member| &member.uuid)
                .eq(retained_order),
            "borrowed field addition changes existing field membership or order"
        );

        let mut additions = BTreeMap::new();
        for record in collection(&mut donor, self.class)?.drain(2..) {
            let id = attribute_member(&record)?.uuid;
            if self.added.contains(&id) {
                ensure!(
                    additions.insert(id, record).is_none(),
                    "duplicate encoded borrowed field"
                );
            }
        }
        ensure!(
            additions.len() == self.added.len(),
            "an added borrowed field has no encoded record"
        );
        let existing: Vec<_> = destination.drain(2..).collect();
        let mut existing = existing.into_iter();
        for id in &self.order {
            let record = additions
                .remove(id)
                .or_else(|| existing.next())
                .context("missing field record")?;
            destination.push(record);
        }
        ensure!(
            existing.next().is_none() && additions.is_empty(),
            "unused field records after merge"
        );
        let [_, count, items @ ..] = destination.as_mut_slice() else {
            bail!("field collection lost its header");
        };
        *count = Brace::atom(items.len());
        deflate_raw(&serialize_row(&stored))
    }
}

fn collection<'a>(row: &'a mut Brace, class: &str) -> Result<&'a mut Vec<Brace>> {
    let root = row
        .as_list_mut()
        .context("object descriptor is not a list")?;
    let [tag, owner, count, collections @ ..] = root.as_mut_slice() else {
        bail!("object descriptor has no collection envelope");
    };
    ensure!(
        tag.as_atom() == Some("1")
            && owner.as_list().is_some()
            && count.as_atom().and_then(|text| text.parse::<usize>().ok())
                == Some(collections.len()),
        "unrecognized object collection envelope"
    );
    let mut matches = collections
        .iter_mut()
        .filter_map(Brace::as_list_mut)
        .filter(|fields| fields.first().and_then(Brace::as_atom) == Some(class));
    let fields = matches.next().context("missing field collection")?;
    ensure!(matches.next().is_none(), "duplicate field collection");
    let [_, count, items @ ..] = fields.as_slice() else {
        bail!("field collection has no header");
    };
    ensure!(
        count.as_atom().and_then(|text| text.parse::<usize>().ok()) == Some(items.len()),
        "field collection count differs from its members"
    );
    Ok(fields)
}
