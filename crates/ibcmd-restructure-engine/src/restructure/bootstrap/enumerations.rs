//! Initial enumeration facts from the existing complete descriptor model.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row_strict,
    common::Header,
    export::{ExportContext, decode_object, write_document},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row, descriptor::enumeration_values,
    service_cache::ENUM_KIND,
};

use crate::restructure::caches::{
    facts::ObjectFacts, plan::enum_type_slots, registry::initial_class,
};
use crate::si::NewRecord;

pub(super) struct Enumeration {
    pub facts: ObjectFacts,
    pub values: Vec<Header>,
    pub(super) class: &'static str,
}

pub(super) fn decode(
    blob: &[u8],
    context: &ExportContext,
    templates: &super::resources::PhysicalTemplates,
    owned: &super::owned_forms::InitialOwnedForms,
) -> Result<Enumeration> {
    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
    let facts = ObjectFacts::parse(ENUM_KIND, &tree)?;
    let bound = templates.verify_owner(ENUM_KIND, &facts.uuid, &tree)?;
    let bound_forms = owned
        .verify_owner(ENUM_KIND, &facts.uuid, &tree)?
        .identities
        .len();
    decode_verified(&tree, facts, context, bound, bound_forms)
}

pub(super) fn decode_verified(
    tree: &ibcmd_restructure::brace::Brace,
    facts: ObjectFacts,
    context: &ExportContext,
    bound: usize,
    bound_forms: usize,
) -> Result<Enumeration> {
    let class = enumeration_values(tree, context.compat.since_8_5_1(), bound, bound_forms)?;
    enum_type_slots(&facts)?;
    let element = decode_object(ENUM_KIND, tree, context)?;
    let document = write_document(&element, &context.version);
    let document = MetadataXml::parse(document.as_bytes())?;
    let object = document.object()?;
    let children = object
        .child("ChildObjects")
        .context("Enum has no children collection")?;
    let mut values = Vec::new();
    let mut names = BTreeSet::new();
    for value in &children.children {
        if matches!(
            value.name.as_str(),
            ibcmd_restructure::service_cache::TEMPLATE_KIND
                | ibcmd_restructure::service_cache::FORM_KIND
        ) {
            continue;
        }
        ensure!(
            value.name == "EnumValue",
            "initial enumeration owned children are not implemented"
        );
        let header = super::restore_projected_header(Header::of_child(value)?);
        ensure!(
            names.insert(header.name.to_lowercase()),
            "enumeration value name is ambiguous"
        );
        values.push(header);
    }
    Ok(Enumeration {
        facts,
        values,
        class,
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
            matches!(standard, 0 | 1),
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
