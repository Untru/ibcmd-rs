//! Exact retained Enum value order and the affected service preimages.

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail, ensure};
use ibcmd_metadata_model::metadata_model::export::names::root_class_kinds;
use ibcmd_restructure::{
    brace::parse_row_strict,
    configuration_service::inflate_complete_row,
    descriptor::layout,
    initial::{InitialTableRows, InitialValue, enumeration},
    names::DbNames,
    schema::{DbSchema, SqlType},
    service_cache::{ENUM_KIND, enumeration_xdto_type, rows},
};
use uuid::Uuid;

use super::{BootstrapProfile, ServiceRow, enumerations};
use crate::{
    restructure::{caches::xdto_types::XdtoModel, names::deflate},
    si,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnumValueChange {
    Reorder,
    Add,
    Remove,
}

pub struct EnumOrderRequest<'a> {
    pub profile: BootstrapProfile,
    pub compatibility: u32,
    pub root: &'a str,
    pub owner: &'a str,
    pub active: &'a [u8],
    pub staged: &'a [u8],
    pub value_change: EnumValueChange,
    pub schema: &'a DbSchema,
    pub db_names: &'a [u8],
    pub registry: &'a [u8],
    pub xdto: &'a [u8],
}

#[derive(Clone, Debug)]
pub struct EnumOrderTransition {
    pub before: InitialTableRows,
    pub after: InitialTableRows,
    pub removed: Option<Uuid>,
}

pub type EnumOrdinals = BTreeMap<[u8; 16], u64>;

impl EnumOrderTransition {
    pub fn retained_ordinals(&self) -> Result<(EnumOrdinals, EnumOrdinals)> {
        ensure!(
            self.before.definition() == self.after.definition(),
            "Enum permutation changes physical schema"
        );
        let before = ordinals(&self.before)?;
        let after = ordinals(&self.after)?;
        ensure!(
            before.keys().eq(after.keys()) && before != after,
            "Enum order requires a retained permutation"
        );
        Ok((before, after))
    }
}

fn ordinals(group: &InitialTableRows) -> Result<EnumOrdinals> {
    group.validate(group.definition())?;
    let [id, order] = group.columns() else {
        bail!("Enum order record width differs");
    };
    ensure!(
        id.sql_type == SqlType::Reference
            && order.sql_type == SqlType::Numeric(10, 0)
            && !id.nullable
            && !order.nullable,
        "Enum order typed columns differ"
    );
    let mut values = BTreeMap::new();
    for row in group.rows() {
        let [
            InitialValue::Reference(id),
            InitialValue::UnsignedDecimal(ordinal),
        ] = row.as_slice()
        else {
            bail!("Enum order typed row differs");
        };
        ensure!(
            values.insert(*id, *ordinal).is_none(),
            "duplicate Enum reference"
        );
    }
    let mut order = values.values().copied().collect::<Vec<_>>();
    order.sort_unstable();
    ensure!(
        order.into_iter().eq(0..u64::try_from(values.len())?),
        "Enum ordinal census differs"
    );
    Ok(values)
}

pub struct EnumOrderProjection {
    pub transition: EnumOrderTransition,
    pub params: [ServiceRow; 2],
}

fn identities(model: &enumerations::Enumeration) -> Result<Vec<Uuid>> {
    Ok(model
        .values
        .iter()
        .map(|value| Uuid::parse_str(&value.uuid))
        .collect::<std::result::Result<_, _>>()?)
}

fn table_number(names: &DbNames, owner: &str) -> Result<u64> {
    names
        .structural_allocation_ledger()?
        .into_values()
        .find(|entry| entry.kind == ENUM_KIND && entry.uuid.eq_ignore_ascii_case(owner))
        .map(|entry| entry.number)
        .context("retained Enum has no DBNames allocation")
}

fn registry(
    packed: &[u8],
    root: &str,
    old: &enumerations::Enumeration,
    new: &enumerations::Enumeration,
    added: Option<Uuid>,
    removed: Option<Uuid>,
) -> Result<Vec<u8>> {
    let text = inflate_complete_row(packed)?;
    let main = si::parse(&text)?;
    let object_class = root_class_kinds()
        .iter()
        .find(|(_, kind)| *kind == ENUM_KIND)
        .context("Enum Registry class missing")?
        .0;
    let mut classes = main.classes.clone();
    let expected = old.records(&mut classes, root, object_class)?;
    ensure!(
        classes == main.classes,
        "retained Enum Registry classes differ"
    );
    let owner = main
        .index_of(&old.facts.uuid)
        .context("retained Enum owner missing from Registry")?;
    let end = main.subtree_end(owner);
    let records = &main.records[owner..end];
    ensure!(
        records.len() == expected.len()
            && records.iter().zip(&expected).all(|(actual, expected)| {
                &text[actual.start..actual.end] == expected.render(main.eol).as_bytes()
            }),
        "retained Enum Registry records or order differ"
    );
    let (text, main) = if let Some(removed) = removed {
        let identity = removed.to_string();
        let index = main
            .index_of(&identity)
            .context("removed Enum value missing from Registry")?;
        ensure!(
            index > owner && index < end && main.subtree_end(index) == index + 1,
            "removed Enum value is not a retained Registry leaf"
        );
        let next = si::edit_records(&text, &main, &[], &[index])?;
        let parsed = si::parse(&next)?;
        ensure!(
            parsed.index_of(&identity).is_none(),
            "removed Enum value survived Registry update"
        );
        (next, parsed)
    } else if let Some(added) = added {
        let identity = added.to_string();
        ensure!(
            main.index_of(&identity).is_none(),
            "fresh Enum value aliases an existing Registry identity"
        );
        let records = new.records(&mut classes, root, object_class)?;
        ensure!(
            classes == main.classes,
            "Enum addition changes Registry classes"
        );
        let record = records
            .into_iter()
            .find(|record| record.uuid.eq_ignore_ascii_case(&identity))
            .context("fresh Enum value is missing from the staged Registry model")?;
        let next = si::insert_records(
            &text,
            &main,
            &[si::Insertion {
                at: end,
                records: vec![record],
            }],
        )?;
        let parsed = si::parse(&next)?;
        (next, parsed)
    } else {
        (text, main)
    };
    let end = main.subtree_end(owner);
    let records = &main.records[owner..end];
    ensure!(
        records.len() == new.values.len() + 1,
        "retained Enum Registry has an unexpected staged value census"
    );
    let mut output = text.clone();
    // Edit from the end so moving differently sized records leaves all
    // earlier byte spans valid.
    for (slot, value) in records[1..].iter().zip(&new.values).rev() {
        let index = main
            .index_of(&value.uuid)
            .context("retained Enum value missing from Registry")?;
        ensure!(
            index > owner && index < end,
            "retained Enum value belongs to a different Registry owner"
        );
        ensure!(
            main.subtree_end(index) == index + 1,
            "retained Enum value is not a Registry leaf"
        );
        let donor = &main.records[index];
        output.splice(
            slot.start..slot.end,
            text[donor.start..donor.end].iter().copied(),
        );
    }
    let verified = si::parse(&output)?;
    ensure!(
        verified.classes == main.classes
            && verified.records[owner + 1..end]
                .iter()
                .map(|record| &record.uuid)
                .eq(new.values.iter().map(|value| &value.uuid)),
        "retained Enum Registry order did not round-trip"
    );
    deflate(&output)
}

fn xdto(
    packed: &[u8],
    old: &enumerations::Enumeration,
    new: &enumerations::Enumeration,
) -> Result<Vec<u8>> {
    let raw = inflate_complete_row(packed)?;
    let mut model = XdtoModel::parse(&raw)?;
    ensure!(
        model.render() == raw,
        "noncanonical retained Enum XDTO envelope"
    );
    let block = |model: &enumerations::Enumeration| {
        let values = model
            .values
            .iter()
            .map(|value| value.name.clone())
            .collect::<Vec<_>>();
        enumeration_xdto_type(&model.facts.name, &values)
    };
    let old_block = block(old)?;
    let new_block = block(new)?;
    let mut matches = model.xml.match_indices(&old_block);
    let start = matches
        .next()
        .context("retained Enum XDTO group differs")?
        .0;
    ensure!(
        matches.next().is_none(),
        "ambiguous retained Enum XDTO group"
    );
    model
        .xml
        .replace_range(start..start + old_block.len(), &new_block);
    deflate(&model.render())
}

pub fn project_existing_enum_order(input: &EnumOrderRequest<'_>) -> Result<EnumOrderProjection> {
    let context = input.profile.context(input.compatibility)?;
    let old = enumerations::decode(input.active, &context)?;
    let new = enumerations::decode(input.staged, &context)?;
    ensure!(
        old.facts.uuid == input.owner && new.facts.uuid == input.owner,
        "retained Enum descriptor identity differs from its owner"
    );
    let old_ids = identities(&old)?;
    let new_ids = identities(&new)?;
    let mut expected = parse_row_strict(&inflate_complete_row(input.active)?)?;
    let staged = parse_row_strict(&inflate_complete_row(input.staged)?)?;
    let layout = layout(ENUM_KIND).context("missing enumeration layout")?;
    let profile = ibcmd_format_schema::ProfileId::from_xml_version(&context.version)
        .context("unknown enumeration target profile")?;
    let (added, removed) = match input.value_change {
        EnumValueChange::Add => (
            Some(layout.insert_existing_enumeration_value(&mut expected, &staged, profile)?),
            None,
        ),
        EnumValueChange::Remove => (
            None,
            Some(layout.remove_existing_enumeration_value(&mut expected, &new_ids, profile)?),
        ),
        EnumValueChange::Reorder => {
            layout.permute_existing_enumeration_values(&mut expected, &new_ids)?;
            (None, None)
        }
    };
    ensure!(
        old_ids != new_ids && expected == staged,
        "Enum value transition changes retained values or other descriptor metadata"
    );
    let names = DbNames::parse_strict(&inflate_complete_row(input.db_names)?)?;
    if let Some(added) = added {
        let added = added.to_string();
        ensure!(
            !names
                .entries
                .iter()
                .any(|entry| entry.uuid.eq_ignore_ascii_case(&added)),
            "fresh Enum value aliases an existing DBNames identity"
        );
    }
    let number = table_number(&names, input.owner)?;
    let generated = |ids: &[Uuid]| {
        let ids = ids.iter().map(|id| *id.as_bytes()).collect::<Vec<_>>();
        enumeration(number, &ids)
    };
    let old_rows = generated(&old_ids)?;
    let new_rows = generated(&new_ids)?;
    let logical = format!("{ENUM_KIND}{number}");
    let found = (0..input.schema.len())
        .filter(|at| {
            input
                .schema
                .view(*at)
                .is_ok_and(|table| table.name() == logical)
        })
        .collect::<Vec<_>>();
    let exact_definition = matches!(found.as_slice(), [at]
        if input.schema.tables()[*at] == old_rows.schema_entry);
    ensure!(
        exact_definition,
        "retained Enum schema entry is missing, ambiguous or different"
    );
    Ok(EnumOrderProjection {
        transition: EnumOrderTransition {
            before: old_rows.records,
            after: new_rows.records,
            removed,
        },
        params: [
            ServiceRow {
                name: rows::REGISTRY.into(),
                bytes: registry(input.registry, input.root, &old, &new, added, removed)?,
            },
            ServiceRow {
                name: rows::XDTO.into(),
                bytes: xdto(input.xdto, &old, &new)?,
            },
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_enum_allocation_uses_the_uuid_identity() {
        let names = DbNames::parse_strict(
            br#"{53,{2,{00112233-4455-4677-8899-AABBCCDDEEFF,"Enum",53},{00112233-4455-4677-8899-AABBCCDDEEFF,"EnumValue",52}}}"#,
        )
        .unwrap();
        assert_eq!(
            table_number(&names, "00112233-4455-4677-8899-aabbccddeeff").unwrap(),
            53
        );
    }
}
