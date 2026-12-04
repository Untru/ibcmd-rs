//! Closed first-publication document journal, column schema and service facts.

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
        entry::{attribute_pattern_types, verify_index_key},
        names::DbNames,
        object::ObjectKind,
        plan::Running,
    },
    si::NewRecord,
};
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::{Header, validate_registry_identity},
    export::ObjectNames,
    localized,
    types::union_exact_patterns,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, serialize_row},
    schema::{
        DbSchema, FieldEntry, PhysicalTable, TableView, TypeEntry, document_journal_entry,
        document_journal_layout as l, physical_tables,
    },
    service_cache::{CACHE_215D232C, DOCUMENT_KIND, TYPE_SET_ORDER},
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(super) const KIND: &str = l::KIND;

struct Column {
    header: Header,
    references: Vec<String>,
    indexing: l::ColumnIndex,
}

pub(super) struct Journal {
    pub header: Header,
    documents: Vec<String>,
    columns: Vec<Column>,
    include_help: bool,
    standard_commands: bool,
    slots: Vec<TypeSlot>,
    pub generated_identities: BTreeSet<Uuid>,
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
    let mut columns = Vec::new();
    let mut column_names = BTreeSet::new();
    if let Some(children) = object.child("ChildObjects") {
        ensure!(
            children
                .children
                .iter()
                .all(|node| node.name == l::COLUMN_KIND || node.name == l::FORM_KIND),
            "unmeasured DocumentJournal owned descriptor"
        );
        for node in children.children_named(l::COLUMN_KIND) {
            let properties = node
                .child("Properties")
                .context("DocumentJournal column properties")?;
            let member = super::restore_projected_header(Header::from_properties(
                node.attr("uuid")
                    .context("DocumentJournal column identity")?,
                properties,
            ));
            validate_registry_identity(&member.name, &member.synonym)?;
            ensure!(
                column_names.insert(member.name.to_lowercase()),
                "duplicate DocumentJournal column name"
            );
            let full = format!("{KIND}.{}.{}.{}", header.name, l::COLUMN_KIND, member.name);
            ensure!(
                names.children.contains(&(full, member.uuid.clone())),
                "DocumentJournal column does not belong to its descriptor"
            );
            let indexing = l::ColumnIndex::from_xml(
                properties
                    .child_text("Indexing")
                    .context("DocumentJournal column indexing")?,
            )
            .context("unknown DocumentJournal column indexing")?;
            let mut references = Vec::new();
            let mut seen = BTreeSet::new();
            for item in properties
                .child("References")
                .context("DocumentJournal column references")?
                .children_named("Item")
            {
                let id = compiler
                    .index
                    .uuid_of(&item.text)
                    .context("DocumentJournal unbound column reference")?;
                ensure!(
                    seen.insert(id.to_owned()),
                    "duplicate DocumentJournal column reference"
                );
                references.push(id.to_owned());
            }
            ensure!(
                !references.is_empty(),
                "DocumentJournal column requires a reference"
            );
            columns.push(Column {
                header: member,
                references,
                indexing,
            });
        }
    }
    ensure!(
        columns.len() == names.children.len(),
        "unrepresented DocumentJournal children"
    );
    let presentation = |key| localized_pairs(&localized(props.child(key)));
    Ok(Journal {
        header,
        documents,
        columns,
        include_help: props
            .child_text("IncludeHelpInContents")
            .context("DocumentJournal help flag")?
            .parse()?,
        standard_commands: props
            .child_text("UseStandardCommands")
            .context("DocumentJournal commands flag")?
            .parse()?,
        slots,
        generated_identities,
        presentations: [
            presentation("ListPresentation")?,
            presentation("ExtendedListPresentation")?,
            presentation("Explanation")?,
        ],
    })
}

impl Journal {
    pub(super) fn column_ids(&self) -> impl Iterator<Item = &str> {
        self.columns
            .iter()
            .map(|column| column.header.uuid.as_str())
    }
    pub(super) fn records(
        &self,
        classes: &mut Vec<String>,
        configuration: &str,
    ) -> Result<Vec<NewRecord>> {
        let mut records = vec![NewRecord {
            uuid: self.header.uuid.clone(),
            parent: configuration.into(),
            kind: initial_class(classes, l::CLASS)?,
            name: self.header.name.clone(),
            synonyms: super::escaped_synonyms(self.header.synonym.clone()),
            flags: (
                u8::from(self.include_help),
                u8::from(self.standard_commands),
            ),
        }];
        if !self.columns.is_empty() {
            let kind = initial_class(classes, l::COLUMN_CLASS)?;
            records.extend(self.columns.iter().map(|column| NewRecord {
                uuid: column.header.uuid.clone(),
                parent: self.header.uuid.clone(),
                kind,
                name: column.header.name.clone(),
                synonyms: super::escaped_synonyms(column.header.synonym.clone()),
                flags: (0, 0),
            }));
        }
        Ok(records)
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
        let documents = self.registered(created)?;
        for column in &self.columns {
            self.column_members(column, &documents)?;
        }
        Ok(())
    }
    fn column_members<'a>(
        &self,
        column: &Column,
        documents: &[&'a Created],
    ) -> Result<Vec<&'a crate::restructure::caches::members::Member>> {
        let mut owners = BTreeSet::new();
        column.references.iter().map(|id|{
            let (owner,member)=documents.iter().find_map(|owner|owner.members.attributes.iter().find(|member|member.uuid==*id).map(|member|(*owner,member))).context("DocumentJournal column reference is not an attribute of a registered document")?;
            ensure!(owners.insert(owner.uuid.as_str()),"DocumentJournal column has more than one reference for a document");
            Ok(member)
        }).collect()
    }
    pub(super) fn allocation_count(&self) -> Option<usize> {
        self.columns.iter().try_fold(1usize, |count, column| {
            count
                .checked_add(1)?
                .checked_add(usize::from(column.indexing != l::ColumnIndex::None))
        })
    }
    pub(super) fn allocate(&self, running: &mut Running, common: &CommonAttributes) -> Result<()> {
        running.allocate(&self.header.uuid, l::TABLE_KIND)?;
        for column in &self.columns {
            running.allocate(&column.header.uuid, "Fld")?;
        }
        for attribute in common.applying(&self.header.uuid) {
            l::ColumnIndex::from_stored(attribute.indexing)
                .context("unknown DocumentJournal common attribute indexing")?;
            if running
                .names_after
                .number_of(&attribute.uuid, "Fld")
                .is_none()
            {
                running.allocate(&attribute.uuid, "Fld")?;
            }
        }
        for column in &self.columns {
            if column.indexing != l::ColumnIndex::None {
                running.allocate(&column.header.uuid, l::BY_FIELD)?;
            }
        }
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
        patterns: &mut Vec<(String, Brace)>,
    ) -> Result<()> {
        let refs = &context.refs;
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
        let mut columns = Vec::new();
        for column in &self.columns {
            let members = self.column_members(column, &registered)?;
            let effective = members
                .iter()
                .map(|member| refs.expanded_pattern(&member.pattern))
                .collect::<Result<Vec<_>>>()?;
            let pattern = union_exact_patterns(&effective)?;
            let field_number = names
                .number_of(&column.header.uuid, "Fld")
                .context("DocumentJournal column number missing")?;
            let types = attribute_pattern_types(&column.header.name, &pattern, refs)?;
            let field = FieldEntry::new(
                &format!("Fld{field_number}"),
                members.len() != registered.len(),
                types,
            );
            let index = (column.indexing != l::ColumnIndex::None)
                .then(|| {
                    names
                        .number_of(&column.header.uuid, l::BY_FIELD)
                        .context("DocumentJournal column index missing")
                })
                .transpose()?;
            if index.is_some() {
                verify_index_key(
                    &field,
                    &column.header.name,
                    "DocumentJournal indexed column",
                )?;
            }
            columns.push((field, column.indexing, index));
            patterns.push((column.header.uuid.clone(), pattern));
        }
        let mut shared_columns = Vec::new();
        for attribute in context.common.applying(&self.header.uuid) {
            let indexing = l::ColumnIndex::from_stored(attribute.indexing)
                .context("unknown DocumentJournal common attribute indexing")?;
            let number = names
                .number_of(&attribute.uuid, "Fld")
                .context("DocumentJournal shared field number missing")?;
            let types = attribute_pattern_types(&attribute.name, &attribute.pattern, refs)?;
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
            &columns,
            &shared_columns,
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
    patterns: &[(String, Brace)],
    collections: &[Collection],
    sections: &mut Vec<Section>,
    synonyms: &mut Synonyms,
    service: &mut BTreeMap<&'static str, Vec<u8>>,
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
    let order = iteration_order(patterns.iter().map(|(id, _)| id.as_str()))?;
    let mut body = vec![Brace::atom(patterns.len())];
    for id in order {
        let (_, pattern) = patterns
            .iter()
            .find(|(key, _)| key == id)
            .expect("input journal column pattern");
        body.extend([Brace::atom(id), pattern.clone()]);
    }
    service.insert(
        CACHE_215D232C,
        serialize_row(&Brace::List(vec![Brace::num(0), Brace::List(body)])),
    );
    Ok(())
}
