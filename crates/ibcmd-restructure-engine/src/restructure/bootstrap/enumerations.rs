//! Initial enumeration facts from the complete schema-owned descriptor.

use std::collections::BTreeSet;

use anyhow::{Context, Result, bail, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict,
    common::Header,
    export::{ExportContext, decode_object, write_document},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID},
    configuration_service::inflate_complete_row,
    descriptor::{InitialEnumValues, layout, validate_initial_enumeration_header},
    service_cache::{ENUM_KIND, ENUM_VALUE_KIND},
};

use crate::restructure::caches::{
    facts::ObjectFacts,
    plan::enum_type_slots,
    registry::initial_class,
    slots::{OwnerSlotRole, RecordMap, owner_record},
};
use crate::si::NewRecord;

pub(super) struct Enumeration {
    pub facts: ObjectFacts,
    pub values: Vec<Header>,
    class: &'static str,
}

pub(super) fn declared<'a>(
    row: &'a Brace,
    context: &ExportContext,
) -> Result<InitialEnumValues<'a>> {
    // The XML reader projects counted prefixes and does not consume every
    // reserved field. Initial publication must instead prove the measured
    // raw owner state before projecting it to service facts.
    let (record, _) = owner_record(row)?;
    let inspection = RecordMap::inspect(ENUM_KIND, record)?;
    let slot = |role| -> Result<&Brace> {
        let fact = inspection
            .shared_present_slots()
            .find(|fact| fact.role() == role)
            .with_context(|| format!("unbound enumeration owner slot {role:?}"))?;
        let [value] = fact.actual() else {
            bail!("unexpected enumeration owner slot width {role:?}");
        };
        Ok(value)
    };
    let Some([wrapper, header]) = slot(OwnerSlotRole::WrappedHeader)?.as_list() else {
        bail!("unadmitted enumeration owner header wrapper");
    };
    ensure!(
        wrapper.as_atom() == Some("0"),
        "unadmitted enumeration owner header revision"
    );
    let profile = ibcmd_format_schema::ProfileId::from_xml_version(&context.version)
        .context("unknown enumeration target profile")?;
    validate_initial_enumeration_header(header, profile)?;

    let Some([zero]) = slot(OwnerSlotRole::StandardAttributes)?.as_list() else {
        bail!("initial enumeration standard attributes are not implemented");
    };
    ensure!(
        zero.as_atom() == Some("0"),
        "unadmitted enumeration standard attributes"
    );
    let Some([version, body]) = slot(OwnerSlotRole::Characteristics)?.as_list() else {
        bail!("unadmitted enumeration characteristics envelope");
    };
    let Some([count]) = body.as_list() else {
        bail!("initial enumeration characteristics are not implemented");
    };
    ensure!(
        version.as_atom() == Some("0") && count.as_atom() == Some("0"),
        "unadmitted enumeration characteristics state"
    );
    layout(ENUM_KIND)
        .context("enumeration schema is absent")?
        .initial_enumeration_values(row, profile)
}

pub(super) fn decode(blob: &[u8], context: &ExportContext) -> Result<Enumeration> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    let declared = declared(&tree, context)?;
    let facts = ObjectFacts::parse(ENUM_KIND, &tree)?;
    enum_type_slots(&facts)?;
    for form in [
        "DefaultListForm",
        "DefaultChoiceForm",
        "AuxiliaryListForm",
        "AuxiliaryChoiceForm",
    ] {
        ensure!(
            facts.slot(form)?.as_atom() == Some(NIL_UUID),
            "initial enumeration owned form references are not implemented"
        );
    }
    let element = decode_object(ENUM_KIND, &tree, context)?;
    let document = write_document(&element, &context.version);
    let document = MetadataXml::parse(document.as_bytes())?;
    let object = document.object()?;
    let properties = object
        .child("Properties")
        .context("enumeration has no properties")?;
    ensure!(
        properties
            .child("Characteristics")
            .is_none_or(|node| node.children.is_empty() && node.text.trim().is_empty()),
        "initial enumeration characteristics are not implemented"
    );
    let children = object
        .child("ChildObjects")
        .context("enumeration has no children collection")?;
    ensure!(
        children.children.len() == declared.values.len(),
        "enumeration value decoder changed the declaration count"
    );
    let mut values = Vec::new();
    let mut names = BTreeSet::new();
    for (value, raw) in children.children.iter().zip(&declared.values) {
        ensure!(
            value.name == ENUM_VALUE_KIND,
            "initial enumeration owned children are not implemented"
        );
        let header = Header::of_child(value)?;
        ensure!(
            super::wire_uuid(&header.uuid)? == super::wire_uuid(raw.uuid)?
                && header.name == raw.name,
            "enumeration value decoder differs from the declared identity"
        );
        ensure!(
            names.insert(header.name.to_lowercase()),
            "enumeration value name is ambiguous"
        );
        values.push(header);
    }
    Ok(Enumeration {
        facts,
        values,
        class: declared.class,
    })
}

impl Enumeration {
    pub fn records(
        &self,
        classes: &mut Vec<String>,
        owner: &str,
        object_class: &str,
    ) -> Result<Vec<NewRecord>> {
        let standard = self.facts.number("UseStandardCommands")?;
        ensure!(
            standard == 0 || standard == 1,
            "invalid enum standard commands flag"
        );
        let mut records = vec![NewRecord {
            uuid: self.facts.uuid.clone(),
            parent: owner.to_owned(),
            kind: initial_class(classes, object_class)?,
            name: self.facts.name.clone(),
            synonyms: super::escaped_synonyms(self.facts.synonym.clone()),
            flags: (0, standard as u8),
        }];
        for value in &self.values {
            records.push(NewRecord {
                uuid: value.uuid.clone(),
                parent: self.facts.uuid.clone(),
                kind: initial_class(classes, self.class)?,
                name: value.name.clone(),
                synonyms: super::escaped_synonyms(value.synonym.clone()),
                flags: (0, 0),
            });
        }
        Ok(records)
    }
}
