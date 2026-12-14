//! Closed first-publication document journal and service facts.

use crate::{
    restructure::{
        caches::{
            facts::localized_pairs,
            names_tables::{NamesTables, NewTable},
            order::iteration_order,
            registry::initial_class,
            root::{Collection, kind_of_class},
            synonyms::Synonyms,
            type_index::{Entry, Section, TypeSlot},
        },
        common::CommonAttributes,
        create::{self, Created},
        entry::{pattern_types, verify_index_key},
        names::DbNames,
        object::ObjectKind,
        plan::Running,
    },
    si::NewRecord,
};
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, common::Header, export::ObjectNames, localized, xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::NIL_UUID,
    schema::{
        DbSchema, FieldEntry, PhysicalTable, TableView, TypeEntry, document_journal_entry,
        document_journal_layout as l, physical_tables,
    },
    service_cache::{DOCUMENT_KIND, TYPE_SET_ORDER},
};
use std::collections::BTreeSet;
use uuid::Uuid;

pub(super) const KIND: &str = l::KIND;

pub(super) struct Journal {
    pub header: Header,
    documents: Vec<String>,
    include_help: bool,
    standard_commands: bool,
    slots: Vec<TypeSlot>,
    presentations: [Vec<(String, String)>; 3],
}

pub(super) fn decode(
    xml: &[u8],
    header: Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
) -> Result<Journal> {
    ensure!(
        names.uuid == header.uuid && names.type_definition.is_none(),
        "invalid DocumentJournal identity"
    );
    let doc = MetadataXml::parse(xml)?;
    let object = doc.object()?;
    let props = object
        .child("Properties")
        .context("DocumentJournal properties")?;
    ensure!(
        props.child_text("DefaultForm").is_some_and(str::is_empty)
            && props.child_text("AuxiliaryForm").is_some_and(str::is_empty),
        "unmeasured DocumentJournal form reference"
    );
    let mut seen = BTreeSet::new();
    let mut documents = Vec::new();
    for item in props
        .child("RegisteredDocuments")
        .context("DocumentJournal registered documents")?
        .children_named("Item")
    {
        let target = compiler
            .index
            .objects
            .get(&item.text)
            .context("DocumentJournal unbound document")?;
        ensure!(
            target.kind == DOCUMENT_KIND && seen.insert(target.uuid.clone()),
            "invalid or duplicate DocumentJournal registered document"
        );
        documents.push(target.uuid.clone());
    }
    ensure!(
        !documents.is_empty(),
        "DocumentJournal requires a registered document"
    );
    ensure!(
        names.types.len() == l::SOURCE_TYPE_SLOTS.len(),
        "DocumentJournal generated type count differs"
    );
    let mut slots = Vec::new();
    let mut generated_identities = BTreeSet::new();
    for (generated, (category, index)) in names.types.iter().zip(l::SOURCE_TYPE_SLOTS) {
        ensure!(
            &generated.category == category,
            "DocumentJournal generated category differs"
        );
        for value in [&generated.type_id, &generated.value_id] {
            ensure!(
                crate::text::is_uuid_text(value),
                "invalid DocumentJournal generated identity spelling"
            );
            let id = Uuid::parse_str(value)?;
            ensure!(
                !id.is_nil()
                    && generated_identities.insert(id)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| !reserved.eq_ignore_ascii_case(value)),
                "DocumentJournal generated identity is nil, aliased or reserved"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: *index,
        });
    }
    ensure!(
        names.children.is_empty()
            && object.child("ChildObjects").is_none_or(|children| children
                .children
                .iter()
                .all(|child| child.name == ibcmd_restructure::service_cache::FORM_KIND)),
        "unrepresented DocumentJournal children"
    );
    let presentation = |key| localized_pairs(&localized(props.child(key)));
    Ok(Journal {
        header,
        documents,
        include_help: props
            .child_text("IncludeHelpInContents")
            .context("DocumentJournal help flag")?
            .parse()?,
        standard_commands: props
            .child_text("UseStandardCommands")
            .context("DocumentJournal commands flag")?
            .parse()?,
        slots,
        presentations: [
            presentation("ListPresentation")?,
            presentation("ExtendedListPresentation")?,
            presentation("Explanation")?,
        ],
    })
}

impl Journal {
    pub(super) fn record(
        &self,
        classes: &mut Vec<String>,
        configuration: &str,
    ) -> Result<NewRecord> {
        Ok(NewRecord {
            uuid: self.header.uuid.clone(),
            parent: configuration.into(),
            kind: initial_class(classes, l::CLASS)?,
            name: self.header.name.clone(),
            synonyms: super::escaped_synonyms(self.header.synonym.clone()),
            flags: (
                u8::from(self.include_help),
                u8::from(self.standard_commands),
            ),
        })
    }
    fn registered<'a>(&self, created: &'a [Created]) -> Result<Vec<&'a Created>> {
        self.documents
            .iter()
            .map(|id| {
                created
                    .iter()
                    .find(|item| item.uuid == *id && item.kind == ObjectKind::Document)
                    .context("DocumentJournal document is missing from physical inventory")
            })
            .collect()
    }
    pub(super) fn bind(&self, created: &[Created]) -> Result<()> {
        self.registered(created)?;
        Ok(())
    }

    pub(super) fn allocate(&self, running: &mut Running, common: &CommonAttributes) -> Result<()> {
        running.allocate(&self.header.uuid, l::TABLE_KIND)?;
        super::physical::allocate_shared_fields(&self.header.uuid, running, common)?;
        for attribute in common.applying(&self.header.uuid) {
            if attribute.indexing != 0
                && running
                    .names_after
                    .number_of(&attribute.uuid, l::BY_FIELD)
                    .is_none()
            {
                running.allocate(&attribute.uuid, l::BY_FIELD)?;
            }
        }
        Ok(())
    }
    pub(super) fn append_names(&self, names: &DbNames, tables: &mut NamesTables) -> Result<()> {
        tables.entries.push(
            NewTable {
                kind: KIND,
                name: &self.header.name,
                object: &self.header.uuid,
                table_number: names
                    .number_of(&self.header.uuid, l::TABLE_KIND)
                    .context("DocumentJournal relation number missing")?,
                ref_type_id: NIL_UUID,
                predecessor: None,
                successor: None,
            }
            .entry()?,
        );
        Ok(())
    }
    pub(super) fn first_document(&self) -> &str {
        &self.documents[0]
    }
    pub(super) fn append_tables(
        &self,
        names: &DbNames,
        context: &create::Context,
        created: &[Created],
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<()> {
        let registered = self.registered(created)?;
        let docs = registered
            .iter()
            .map(|doc| {
                names
                    .number_of(&doc.uuid, DOCUMENT_KIND)
                    .context("DocumentJournal document number missing")
            })
            .collect::<Result<Vec<_>>>()?;
        let types = number_types(&registered)?;
        let mut shared_columns = Vec::new();
        for attribute in context.common.applying(&self.header.uuid) {
            let indexing = l::ColumnIndex::from_stored(attribute.indexing)
                .context("unknown DocumentJournal common attribute indexing")?;
            let number = names
                .number_of(&attribute.uuid, "Fld")
                .context("DocumentJournal shared field number missing")?;
            let types = pattern_types(&attribute.pattern, &context.refs)?;
            let field = FieldEntry::new(
                &format!("Fld{number}"),
                registered
                    .iter()
                    .any(|document| !attribute.applies_to(&document.uuid)),
                types,
            );
            let index = (indexing != l::ColumnIndex::None)
                .then(|| {
                    names
                        .number_of(&attribute.uuid, l::BY_FIELD)
                        .context("DocumentJournal shared field index missing")
                })
                .transpose()?;
            if index.is_some() {
                verify_index_key(
                    &field,
                    &attribute.name,
                    "DocumentJournal indexed shared field",
                )?;
            }
            shared_columns.push((field, indexing, index));
        }
        let entry = document_journal_entry(
            names
                .number_of(&self.header.uuid, l::TABLE_KIND)
                .context("DocumentJournal table number missing")?,
            &docs,
            types,
            shared_columns,
        )?;
        tables.extend(physical_tables(&TableView::new(&entry)?)?);
        schema.append_initial(entry)?;
        Ok(())
    }
}

fn number_types(registered: &[&Created]) -> Result<Vec<TypeEntry>> {
    let mut strings = Vec::new();
    let mut numeric = 0u64;
    for document in registered {
        let length = u64::try_from(document.facts.number("NumberLength")?)?;
        ensure!(
            length > 0,
            "unmeasured zero-length DocumentJournal document number"
        );
        match document.facts.number("NumberType")? {
            0 => numeric = numeric.max(length),
            1 => {
                let variable = match document.facts.number("NumberAllowedLength")? {
                    0 => false,
                    1 => true,
                    _ => anyhow::bail!("unmeasured DocumentJournal document number length mode"),
                };
                strings.push((length, variable));
            }
            _ => anyhow::bail!("unmeasured DocumentJournal document number type"),
        }
    }
    let mut result = Vec::new();
    if numeric > 0 && !strings.is_empty() {
        result.push(TypeEntry::new("E", 0, 0, "", 0));
    }
    if numeric > 0 {
        result.push(TypeEntry::new("N", numeric, 0, "", 0));
    }
    if let Some(length) = strings.iter().map(|(length, _)| *length).max() {
        // Different fixed widths retain the largest fixed domain, as in
        // ordinary finite journal column strings. Only a variable contributor
        // makes Number variable.
        let variable = strings.iter().any(|(_, variable)| *variable);
        result.push(TypeEntry::new(
            "S",
            if variable {
                0x8000_0000 | length
            } else {
                length
            },
            0,
            "",
            0,
        ));
    }
    Ok(result)
}

pub(super) fn append_caches(
    items: &[Journal],
    collections: &[Collection],
    sections: &mut Vec<Section>,
    synonyms: &mut Synonyms,
) -> Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let order = iteration_order(items.iter().map(|item| item.header.uuid.as_str()))?;
    sections.push(Section {
        class: l::CLASS.into(),
        entries: order
            .into_iter()
            .map(|id| {
                let owner = items
                    .iter()
                    .find(|item| item.header.uuid == id)
                    .expect("input DocumentJournal");
                Entry {
                    object: id.into(),
                    types: owner.slots.clone(),
                }
            })
            .collect(),
    });
    for item in items {
        for (property, pairs) in [
            "ListPresentation",
            "ExtendedListPresentation",
            "Explanation",
        ]
        .into_iter()
        .zip(&item.presentations)
        {
            if !pairs.is_empty() {
                synonyms.add_initial_object(
                    property,
                    &item.header.uuid,
                    pairs,
                    collections,
                    &kind_of_class,
                )?;
            }
        }
    }
    Ok(())
}
