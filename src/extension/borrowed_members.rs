//! Merge newly borrowed members into a stored extension descriptor.
//!
//! This only compiles the proposal. It does not make the descriptor eligible
//! for staging or prove that the referenced members exist in the active base.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};

use crate::metadata_model::brace::{Brace, parse_row, serialize_row};
use crate::metadata_model::registers::IR_RESOURCES;
use crate::metadata_model::xml::Element;
use crate::metadata_model::{DescriptorContext, brace::NIL_UUID};
use crate::module_blob::{deflate_raw, inflate_raw};
use ibcmd_restructure::descriptor::{Coll, layout};
use ibcmd_restructure_engine::restructure::caches::members::{
    DOCUMENT_ATTRIBUTES, attribute_member,
};

pub(crate) struct BorrowedMembers {
    class: &'static str,
    order: Vec<String>,
    added: BTreeSet<String>,
    read_identity: fn(&Brace) -> Result<String>,
}

impl BorrowedMembers {
    pub(crate) fn identify(
        object: &Element,
        before: &BTreeSet<String>,
        after: &BTreeSet<String>,
    ) -> Result<Option<Self>> {
        type Reader = fn(&Brace) -> Result<String>;
        let (tag, class, read_identity): (&str, &str, Reader) = match object.name.as_str() {
            "Document" => ("Attribute", DOCUMENT_ATTRIBUTES, field_identity),
            "InformationRegister" => ("Resource", IR_RESOURCES, field_identity),
            "Enum" => {
                let class = layout("Enum")
                    .and_then(|layout| {
                        layout.collections.iter().find_map(|(class, kind)| {
                            matches!(kind, Coll::EnumValues).then_some(*class)
                        })
                    })
                    .context("missing enumeration value collection layout")?;
                ("EnumValue", class, enum_value_identity)
            }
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
            let identity = child.attr("uuid").context("borrowed member has no uuid")?;
            let id = uuid::Uuid::parse_str(identity)?.to_string();
            ensure!(seen.insert(id.clone()), "duplicate member identity {id}");
            if added.contains(&id) {
                let properties = child
                    .child("Properties")
                    .context("borrowed member has no Properties")?;
                if properties.child_text("ObjectBelonging") != Some("Adopted") {
                    return Ok(None);
                }
                let base = properties
                    .child_text("ExtendedConfigurationObject")
                    .context("borrowed member has no base identity")?;
                let base = uuid::Uuid::parse_str(base)?.to_string();
                ensure!(
                    base != NIL_UUID && base != id,
                    "borrowed member has an invalid base identity"
                );
                ensure!(
                    borrowed.insert(base),
                    "duplicate base identity for new borrowed members"
                );
            }
            order.push(id);
        }
        Ok(added.is_subset(&seen).then_some(Self {
            class,
            order,
            added,
            read_identity,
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
            .map(self.read_identity)
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            before_order.iter().eq(retained_order),
            "borrowed member addition changes existing membership or order"
        );

        let mut additions = BTreeMap::new();
        for record in collection(&mut donor, self.class)?.drain(2..) {
            let id = (self.read_identity)(&record)?;
            if self.added.contains(&id) {
                ensure!(
                    additions.insert(id, record).is_none(),
                    "duplicate encoded borrowed member"
                );
            }
        }
        ensure!(
            additions.len() == self.added.len(),
            "an added borrowed member has no encoded record"
        );
        let existing: Vec<_> = destination.drain(2..).collect();
        let mut existing = existing.into_iter();
        for id in &self.order {
            let record = additions
                .remove(id)
                .or_else(|| existing.next())
                .context("missing member record")?;
            destination.push(record);
        }
        ensure!(
            existing.next().is_none() && additions.is_empty(),
            "unused member records after merge"
        );
        let [_, count, items @ ..] = destination.as_mut_slice() else {
            bail!("member collection lost its header");
        };
        *count = Brace::atom(items.len());
        deflate_raw(&serialize_row(&stored))
    }
}

fn field_identity(item: &Brace) -> Result<String> {
    Ok(attribute_member(item)?.uuid)
}

fn enum_value_identity(item: &Brace) -> Result<String> {
    let [body, flags] = item.as_list().unwrap_or_default() else {
        bail!("invalid enumeration value wrapper");
    };
    let [version, header, rest @ ..] = body.as_list().unwrap_or_default() else {
        bail!("missing enumeration value header");
    };
    ensure!(
        flags.as_atom() == Some("0")
            && matches!(
                (version.as_atom(), rest.len()),
                (Some("0"), 0) | (Some("1"), 1)
            ),
        "unrecognized enumeration value layout"
    );
    let [tag, identity, ..] = header.as_list().unwrap_or_default() else {
        bail!("missing enumeration value identity");
    };
    let [version, flags, id] = identity.as_list().unwrap_or_default() else {
        bail!("invalid enumeration value identity");
    };
    ensure!(
        tag.as_atom() == Some("3")
            && version.as_atom() == Some("1")
            && flags.as_atom() == Some("0"),
        "unrecognized enumeration value identity"
    );
    Ok(uuid::Uuid::parse_str(id.as_atom().context("missing enumeration value uuid")?)?.to_string())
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
    let fields = matches.next().context("missing member collection")?;
    ensure!(matches.next().is_none(), "duplicate member collection");
    let [_, count, items @ ..] = fields.as_slice() else {
        bail!("member collection has no header");
    };
    ensure!(
        count.as_atom().and_then(|text| text.parse::<usize>().ok()) == Some(items.len()),
        "member collection count differs from its members"
    );
    Ok(fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_a_borrowed_enum_value_in_source_order() -> Result<()> {
        const ENUM: &str =
            include_str!("../../tests/fixtures/external/adopted/props_all/Enums/Перечисление.xml");
        const ARCHIVE: &[u8] =
            include_bytes!("../../tests/fixtures/external/adopted/props_all/input.cfe");
        const OWNER: &str = "e3000000-0000-4000-8000-000000000006";
        const FIRST: &str = "e3000000-0000-4000-8000-000000000100";
        const ADDED: &str = "e3000000-0000-4000-8000-000000000101";
        const ADDED_BASE: &str = "b3000000-0000-4000-8000-000000000101";

        let root = crate::test_scratch::TestScratch::new("borrowed-enum-value");
        let path = root.join("Enums/Перечисление.xml");
        std::fs::create_dir(path.parent().unwrap())?;
        std::fs::write(
            root.join("Configuration.xml"),
            include_bytes!("../../tests/fixtures/external/adopted/props_all/Configuration.xml"),
        )?;
        let value = format!(
            "<EnumValue uuid=\"{ADDED}\"><InternalInfo/><Properties><ObjectBelonging>Adopted</ObjectBelonging><Name>Second</Name><Comment/><ExtendedConfigurationObject>{ADDED_BASE}</ExtendedConfigurationObject></Properties></EnumValue>"
        );
        let xml = ENUM.replacen("</ChildObjects>", &format!("{value}</ChildObjects>"), 1);
        std::fs::write(&path, &xml)?;
        let metadata = crate::metadata_model::xml::MetadataXml::parse(xml.as_bytes())?;
        let before = [OWNER.into(), FIRST.into()].into_iter().collect();
        let after = [OWNER.into(), FIRST.into(), ADDED.into()]
            .into_iter()
            .collect();
        let additions = BorrowedMembers::identify(metadata.object()?, &before, &after)?
            .context("borrowed enumeration value was refused")?;
        let removed = [OWNER.into(), ADDED.into()].into_iter().collect();
        assert!(BorrowedMembers::identify(metadata.object()?, &before, &removed)?.is_none());

        let archive = ibcmd_cf::archive::decode_archive_uniform(
            std::io::Cursor::new(ARCHIVE),
            ibcmd_core::limits::ResourceLimits::for_input_bytes(ARCHIVE.len() as u64),
            ibcmd_core::artifact::StorageProfileId::parse("mssql-extension-8.3.27")?,
            ibcmd_core::storage::StorageProvenance::new("generated adopted enumeration baseline")?,
            ibcmd_cf::payload::PayloadEncoding::RawDeflate,
        )?;
        let entry = archive
            .image()
            .entries()
            .iter()
            .find(|entry| entry.logical_key().as_str() == OWNER)
            .context("enumeration missing from the fixture")?;
        let context = DescriptorContext::new(&root, "2.20")?;
        let packed = additions.compile(
            "Enum",
            &path,
            xml.as_bytes(),
            &context,
            entry.packed_payload(),
        )?;
        let mut stored = parse_row(&inflate_raw(entry.packed_payload())?)?;
        let mut result = parse_row(&inflate_raw(&packed)?)?;
        let items = collection(&mut result, additions.class)?;
        let added = items.pop().context("borrowed enumeration value absent")?;
        assert_eq!(items[2], collection(&mut stored, additions.class)?[2]);
        let added = String::from_utf8(serialize_row(&added))?;
        assert!(added.contains(ADDED) && added.contains(ADDED_BASE));
        items[1] = Brace::num(1);
        assert_eq!(stored, result);
        Ok(())
    }
}
