//! Initial Sequence service and physical inventory, bound to declared documents.
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::{Header, validate_registry_identity},
    export::ObjectNames,
    types::type_pattern,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID, serialize_row},
    schema::{
        DbSchema, FieldEntry, PhysicalTable, TableView, physical_tables, sequence_entries,
        sequence_layout as l,
    },
    service_cache::{CACHE_59274B8D, DOCUMENT_KIND, TYPE_SET_ORDER},
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

use crate::{
    restructure::{
        caches::{
            names_tables::{Entry as NameEntry, NamesTables, TableRef},
            order::iteration_order,
            registry::initial_class,
            type_index::{Entry, Section, TypeSlot},
            type_sets::TypeSets,
            xdto_types::{RefNames, XdtoModel, attribute_property},
        },
        common::CommonAttributes,
        create::Created,
        entry::{RefTables, attribute_pattern_types, verify_index_key},
        names::DbNames,
        object::ObjectKind,
        plan::Running,
    },
    si::NewRecord,
};

pub(super) const KIND: &str = l::KIND;

struct Recorder {
    id: String,
    name: String,
}
pub(super) struct Dimension {
    pub header: Header,
    pub pattern: Brace,
    document_map: Vec<String>,
}
pub(super) struct Sequence {
    pub header: Header,
    recorders: Vec<Recorder>,
    pub dimensions: Vec<Dimension>,
    slots: Vec<TypeSlot>,
    pub generated_identities: BTreeSet<Uuid>,
}

pub(super) fn decode(
    xml: &[u8],
    header: Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
) -> Result<Sequence> {
    ensure!(
        names.uuid == header.uuid && names.type_definition.is_none(),
        "invalid Sequence identity"
    );
    let doc = MetadataXml::parse(xml)?;
    let object = doc.object()?;
    let props = object.child("Properties").context("Sequence properties")?;
    let mut recorders = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in props
        .child("Documents")
        .context("Sequence Documents")?
        .children_named("Item")
    {
        let target = compiler
            .index
            .objects
            .get(&entry.text)
            .context("Sequence recorder is not a declared document")?;
        ensure!(
            target.kind == DOCUMENT_KIND && seen.insert(target.uuid.clone()),
            "invalid or duplicate Sequence recorder"
        );
        let name = entry
            .text
            .strip_prefix("Document.")
            .context("Sequence recorder name")?;
        recorders.push(Recorder {
            id: target.uuid.clone(),
            name: name.into(),
        });
    }
    ensure!(
        !recorders.is_empty(),
        "Sequence requires at least one document"
    );
    ensure!(
        props
            .child("RegisterRecords")
            .context("Sequence RegisterRecords")?
            .children
            .is_empty(),
        "Sequence register-record mappings require their physical contract"
    );
    ensure!(
        names.types.len() == l::SOURCE_TYPE_SLOTS.len(),
        "Sequence generated type count differs"
    );
    let mut slots = Vec::new();
    let mut generated_identities = BTreeSet::new();
    for (generated, (category, index)) in names.types.iter().zip(l::SOURCE_TYPE_SLOTS) {
        ensure!(
            &generated.category == category,
            "Sequence generated category differs"
        );
        for value in [&generated.type_id, &generated.value_id] {
            ensure!(
                crate::text::is_uuid_text(value),
                "invalid Sequence generated identity spelling"
            );
            let id = Uuid::parse_str(value)?;
            ensure!(
                !id.is_nil()
                    && generated_identities.insert(id)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| !reserved.eq_ignore_ascii_case(value)),
                "Sequence generated identity is nil, aliased or reserved"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: *index,
        });
    }
    let slots = l::NATIVE_SLOT_ORDER
        .iter()
        .map(|order| {
            slots
                .iter()
                .find(|slot| slot.index == *order)
                .cloned()
                .context("Sequence emitted type slot missing")
        })
        .collect::<Result<Vec<_>>>()?;
    let mut dimensions = Vec::new();
    let mut unique_names = BTreeSet::new();
    if let Some(children) = object.child("ChildObjects") {
        for dimension in children.children_named("Dimension") {
            let props = dimension
                .child("Properties")
                .context("Sequence dimension properties")?;
            let member = Header::from_properties(
                dimension
                    .attr("uuid")
                    .context("Sequence dimension identity")?,
                props,
            );
            validate_registry_identity(&member.name, &member.synonym)?;
            ensure!(
                unique_names.insert(member.name.to_lowercase()),
                "duplicate Sequence dimension name"
            );
            let full = format!("Sequence.{}.Dimension.{}", header.name, member.name);
            ensure!(
                names.children.contains(&(full, member.uuid.clone())),
                "Sequence dimension does not belong to its descriptor"
            );
            ensure!(
                props
                    .child("RegisterRecordsMap")
                    .context("Sequence dimension RegisterRecordsMap")?
                    .children
                    .is_empty(),
                "Sequence register-record dimension map is not implemented"
            );
            let mut document_map = Vec::new();
            let mut mapped = BTreeSet::new();
            for reference in props
                .child("DocumentMap")
                .context("Sequence dimension DocumentMap")?
                .children_named("Item")
            {
                let id = compiler
                    .index
                    .uuid_of(&reference.text)
                    .context("Sequence dimension has an unbound document member")?;
                ensure!(
                    mapped.insert(id.to_owned()),
                    "duplicate Sequence dimension mapped member"
                );
                document_map.push(id.to_owned());
            }
            dimensions.push(Dimension {
                header: member,
                pattern: type_pattern(props.child("Type"), compiler)?,
                document_map,
            });
        }
    }
    ensure!(
        dimensions.len() == names.children.len(),
        "unrepresented Sequence children"
    );
    Ok(Sequence {
        header,
        recorders,
        dimensions,
        slots,
        generated_identities,
    })
}

impl Sequence {
    pub(super) fn records(
        &self,
        classes: &mut Vec<String>,
        configuration: &str,
    ) -> Result<Vec<NewRecord>> {
        let mut result = vec![NewRecord {
            uuid: self.header.uuid.clone(),
            parent: configuration.into(),
            kind: initial_class(classes, l::CLASS)?,
            name: self.header.name.clone(),
            synonyms: super::escaped_synonyms(self.header.synonym.clone()),
            flags: (0, 0),
        }];
        if !self.dimensions.is_empty() {
            let kind = initial_class(classes, l::DIMENSION_CLASS)?;
            for child in &self.dimensions {
                result.push(NewRecord {
                    uuid: child.header.uuid.clone(),
                    parent: self.header.uuid.clone(),
                    kind,
                    name: child.header.name.clone(),
                    synonyms: super::escaped_synonyms(child.header.synonym.clone()),
                    flags: (0, 0),
                });
            }
        }
        Ok(result)
    }
    pub(super) fn bind(&self, created: &[Created]) -> Result<()> {
        let mut documents = Vec::new();
        for recorder in &self.recorders {
            let owner = created
                .iter()
                .find(|item| item.uuid == recorder.id && item.kind == ObjectKind::Document)
                .context("Sequence recorder is not in the physical document inventory")?;
            ensure!(
                owner.facts.name == recorder.name,
                "Sequence recorder name differs"
            );
            documents.push(owner);
        }
        for dimension in &self.dimensions {
            for mapping in &dimension.document_map {
                ensure!(
                    documents.iter().any(|owner| owner
                        .members
                        .attributes
                        .iter()
                        .any(|member| member.uuid == *mapping)),
                    "Sequence dimension map is not an attribute of a declared recorder"
                );
            }
        }
        Ok(())
    }

    /// Native refuses a mapped document attribute with incompatible type.
    /// Compare the complete declared patterns after defined-type expansion.
    pub(super) fn validate_mapped_types(
        &self,
        created: &[Created],
        refs: &RefTables,
    ) -> Result<()> {
        for dimension in &self.dimensions {
            let expected = refs.expanded_pattern(&dimension.pattern)?;
            for mapping in &dimension.document_map {
                let member = created
                    .iter()
                    .flat_map(|owner| &owner.members.attributes)
                    .find(|member| member.uuid == *mapping)
                    .context("Sequence mapped attribute no longer exists")?;
                ensure!(
                    refs.expanded_pattern(&member.pattern)? == expected,
                    "Sequence mapped attribute type differs from its dimension"
                );
            }
        }
        Ok(())
    }
    pub(super) fn allocate(&self, running: &mut Running, common: &CommonAttributes) -> Result<()> {
        running.allocate(&self.header.uuid, l::TABLE_KIND)?;
        for dimension in &self.dimensions {
            running.allocate(&dimension.header.uuid, "Fld")?;
        }
        for attribute in common.applying(&self.header.uuid) {
            if running
                .names_after
                .number_of(&attribute.uuid, "Fld")
                .is_none()
            {
                running.allocate(&attribute.uuid, "Fld")?;
            }
            if attribute.indexing != 0
                && running
                    .names_after
                    .number_of(&attribute.uuid, l::SHARED_INDEX_KIND)
                    .is_none()
            {
                running.allocate(&attribute.uuid, l::SHARED_INDEX_KIND)?;
            }
        }
        running.allocate(&self.header.uuid, l::BOUNDARY_KIND)?;
        Ok(())
    }
    pub(super) fn append_names(&self, names: &DbNames, tables: &mut NamesTables) -> Result<()> {
        for (kind, suffix, ru_suffix, flag) in [
            (l::TABLE_KIND, "", "", 1),
            (
                l::BOUNDARY_KIND,
                l::BOUNDARY_NAME,
                l::RUSSIAN_BOUNDARY_NAME,
                2,
            ),
        ] {
            let number = names
                .number_of(&self.header.uuid, kind)
                .context("Sequence relation number missing")?;
            let extra = if suffix.is_empty() {
                String::new()
            } else {
                format!(".{suffix}")
            };
            let ru_extra = if ru_suffix.is_empty() {
                String::new()
            } else {
                format!(".{ru_suffix}")
            };
            tables.entries.push(NameEntry {
                name: format!("{}.{}{extra}", l::KIND, self.header.name),
                russian_name: format!("{}.{}{ru_extra}", l::RUSSIAN_KIND, self.header.name),
                object: self.header.uuid.clone(),
                a: flag,
                b: 0,
                table: Some(TableRef {
                    sql: format!("{kind}{number}"),
                    number,
                    type_id: NIL_UUID.into(),
                }),
            });
        }
        Ok(())
    }
    pub(super) fn append_tables(
        &self,
        names: &DbNames,
        refs: &RefTables,
        common: &CommonAttributes,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<()> {
        let main = names
            .number_of(&self.header.uuid, l::TABLE_KIND)
            .context("Sequence main table missing")?;
        let boundary = names
            .number_of(&self.header.uuid, l::BOUNDARY_KIND)
            .context("Sequence boundary table missing")?;
        let recorders = self
            .recorders
            .iter()
            .map(|doc| {
                names
                    .number_of(&doc.id, DOCUMENT_KIND)
                    .context("Sequence recorder table missing")
            })
            .collect::<Result<Vec<_>>>()?;
        let dimensions = self
            .dimensions
            .iter()
            .map(|dim| {
                let number = names
                    .number_of(&dim.header.uuid, "Fld")
                    .context("Sequence dimension number missing")?;
                let types = attribute_pattern_types(&dim.header.name, &dim.pattern, refs)?;
                let field = FieldEntry::new(&format!("Fld{number}"), false, types);
                verify_index_key(&field, &dim.header.name, "Sequence dimension")?;
                Ok(field)
            })
            .collect::<Result<Vec<_>>>()?;
        let shared = common
            .applying(&self.header.uuid)
            .into_iter()
            .map(|attribute| {
                let number = names
                    .number_of(&attribute.uuid, "Fld")
                    .context("Sequence shared field missing")?;
                let types = attribute_pattern_types(&attribute.name, &attribute.pattern, refs)?;
                let index = (attribute.indexing != 0)
                    .then(|| {
                        names
                            .number_of(&attribute.uuid, l::SHARED_INDEX_KIND)
                            .context("Sequence shared field index missing")
                    })
                    .transpose()?;
                let field = FieldEntry::new(&format!("Fld{number}"), false, types);
                if index.is_some() {
                    verify_index_key(&field, &attribute.name, "indexed Sequence common attribute")?;
                }
                Ok((field, index))
            })
            .collect::<Result<Vec<_>>>()?;
        for entry in sequence_entries(main, boundary, &recorders, &dimensions, &shared)? {
            tables.extend(physical_tables(&TableView::new(&entry)?)?);
            schema.append_initial(entry)?;
        }
        Ok(())
    }
    pub(super) fn append_xdto(
        &self,
        tables: &RefTables,
        refs: &RefNames,
        common: &CommonAttributes,
        model: &mut XdtoModel,
    ) -> Result<()> {
        let mut properties = Vec::new();
        for dimension in &self.dimensions {
            properties.push(attribute_property(
                &dimension.header.name,
                &tables.expanded_pattern(&dimension.pattern)?,
                false,
                refs,
            )?);
        }
        for attribute in common.applying(&self.header.uuid) {
            properties.push(attribute_property(
                &attribute.name,
                &tables.expanded_pattern(&attribute.pattern)?,
                false,
                refs,
            )?);
        }
        let recorder = if self.recorders.len() == 1 {
            Some(self.recorders[0].name.as_str())
        } else {
            None
        };
        model.append_initial_sequence(&self.header.name, recorder, &properties)
    }
}

pub(super) fn append_caches(
    items: &[Sequence],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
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
                let item = items
                    .iter()
                    .find(|item| item.header.uuid == id)
                    .expect("input Sequence");
                Entry {
                    object: id.into(),
                    types: item.slots.clone(),
                }
            })
            .collect(),
    });
    for item in items {
        sets.add_object(
            l::KIND,
            &item
                .slots
                .iter()
                .map(|slot| (slot.index, slot.type_id.clone()))
                .collect::<Vec<_>>(),
        )?;
    }
    let mut relations = vec![Brace::num(0), Brace::atom(items.len())];
    for item in items {
        // Reversed and multiple-document controls establish the native first
        // declared recorder, not the physical or hash ordering of documents.
        relations.push(Brace::List(vec![
            Brace::atom(&item.header.uuid),
            Brace::atom(&item.recorders[0].id),
        ]));
    }
    service.insert(CACHE_59274B8D, serialize_row(&Brace::List(relations)));
    Ok(())
}
