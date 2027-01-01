//! Verified ordinary initial information registers and their derived state.
use crate::{
    restructure::{
        caches::{
            help_props::Entry as HelpEntry,
            names_tables::{Entry as NameEntry, NamesTables, TableRef},
            order::iteration_order,
            owner_map::Entry as OwnerEntry,
            registry::initial_class,
            root::{Collection, kind_of_class},
            synonyms::Synonyms,
            type_index::{Entry, Section, TypeSlot},
            type_sets::TypeSets,
            xdto_types::{
                RefNames, XdtoModel, information_register_property, primitive_property,
                reference_property,
            },
        },
        common::CommonAttributes,
        create::Created,
        entry::{RefTables, pattern_types},
        names::DbNames,
        object::ObjectKind,
        plan::Running,
    },
    si::NewRecord,
};
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    common::{Header, Localized, validate_registry_identity},
    export::ObjectNames,
    types::{builtin_type_qname, type_pattern},
    xml::{Element, MetadataXml},
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID},
    schema::{
        DbSchema, FieldEntry, InformationRegisterRelations, PhysicalTable, TableView,
        information_register_entries, information_register_layout as l, physical_tables,
    },
    service_cache::{DOCUMENT_KIND, TYPE_SET_ORDER},
};
use l::MemberKind;
use std::collections::BTreeSet;
pub(super) const KIND: &str = l::KIND;

pub(super) struct Member {
    pub header: Header,
    pub pattern: Brace,
    kind: MemberKind,
}

pub(super) struct InformationRegister {
    pub header: Header,
    pub members: Vec<Member>,
    pub commands: Vec<super::common_commands::CommandFacts>,
    slots: Vec<TypeSlot>,
    periodic: bool,
    subordinate: bool,
    slice_first: bool,
    slice_last: bool,
    include_help: bool,
    standard_commands: bool,
    presentations: Vec<(&'static str, Localized)>,
}

fn validate_binary_storage(properties: &Element) -> Result<()> {
    ensure!(
        properties
            .child_text("BinaryDataStorageLocationUse")
            .is_none_or(|v| v == l::DEFAULT_BINARY_LOCATION),
        "unmeasured information register binary storage location"
    );
    ensure!(
        properties
            .child_text("BinaryDataStorageLocationUseField")
            .is_none_or(str::is_empty),
        "information register BinaryDataStorageLocationUseField requires a measured physical layout"
    );
    Ok(())
}

/// This reader consumes the same decoded descriptor used for the strict
/// immutable source roundtrip. No new numeric descriptor coordinates.
pub(super) fn decode(
    xml: &[u8],
    path: &std::path::Path,
    header: Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
) -> Result<InformationRegister> {
    ensure!(
        names.uuid == header.uuid && names.type_definition.is_none(),
        "invalid register descriptor identity"
    );
    validate_registry_identity(&header.name, &header.synonym)?;
    let doc = MetadataXml::parse(xml)?;
    let object = doc.object()?;
    let props = object
        .child("Properties")
        .context("information register properties")?;
    let periodic = match props.child_text("InformationRegisterPeriodicity") {
        Some(l::NONPERIODIC) => false,
        Some(value) if l::PERIODIC.contains(&value) => true,
        _ => anyhow::bail!("information register periodicity has no measured schema"),
    };
    let subordinate = match props.child_text("WriteMode") {
        Some(l::INDEPENDENT) => false,
        Some(l::SUBORDINATE) => true,
        _ => anyhow::bail!("invalid information register write mode"),
    };
    ensure!(
        !periodic || !subordinate,
        "unmeasured periodical recorder register"
    );
    for prop in [
        "DefaultRecordForm",
        "DefaultListForm",
        "AuxiliaryRecordForm",
        "AuxiliaryListForm",
    ] {
        ensure!(
            props.child_text(prop).is_some_and(str::is_empty),
            "information register form references require their own service contract"
        );
    }
    ensure!(
        props.child_text("DataHistory") == Some(l::NO_DATA_HISTORY),
        "information register data-history relations are not implemented"
    );
    let flag = |name: &str| -> Result<bool> {
        props
            .child_text(name)
            .context("missing information register flag")?
            .parse()
            .with_context(|| format!("invalid information register {name}"))
    };
    let mut slots = Vec::new();
    let mut local_ids = BTreeSet::new();
    ensure!(
        names.types.len() == l::SOURCE_TYPE_SLOTS.len(),
        "information register generated type count differs"
    );
    for (generated, (category, index)) in names.types.iter().zip(l::SOURCE_TYPE_SLOTS) {
        ensure!(
            &generated.category == category,
            "information register generated type order differs"
        );
        for value in [&generated.type_id, &generated.value_id] {
            let id = super::wire_uuid(value)?;
            let builtin = builtin_type_qname(&id.to_string()).is_some();
            ensure!(
                !builtin
                    && local_ids.insert(id)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|key| !key.eq_ignore_ascii_case(value)),
                "information register generated identity is reserved or aliased"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: *index,
        });
    }
    let mut members = Vec::new();
    let mut commands = Vec::new();
    let mut unique_names = BTreeSet::new();
    if let Some(children) = object.child("ChildObjects") {
        for child in &children.children {
            let p = child
                .child("Properties")
                .context("information register member properties")?;
            let member = Header::from_properties(
                child
                    .attr("uuid")
                    .context("information register member identity")?,
                p,
            );
            validate_registry_identity(&member.name, &member.synonym)?;
            ensure!(
                unique_names.insert(member.name.to_lowercase()),
                "invalid or duplicate information register member name"
            );
            let full = format!("{KIND}.{}.{}.{}", header.name, child.name, member.name);
            ensure!(
                names.children.contains(&(full, member.uuid.clone())),
                "information register member has no declared owner"
            );
            if child.name == l::COMMAND_XML {
                let command =
                    super::common_commands::decode_element(child, l::COMMAND_XML, path, compiler)?;
                commands.push(command);
                continue;
            }
            let kind = MemberKind::from_xml(&child.name)
                .context("unmeasured information register member class")?;
            ensure!(
                p.child_text("Indexing") == Some(l::NO_INDEX),
                "indexed information register member requires its own measured layout"
            );
            if kind == MemberKind::Dimension {
                ensure!(
                    p.child_text("Master")
                        .and_then(|value| value.parse::<bool>().ok())
                        == Some(false),
                    "master information register dimension requires its own physical contract"
                );
            } else {
                validate_binary_storage(p)?;
            }
            members.push(Member {
                header: member,
                pattern: type_pattern(p.child("Type"), compiler)?,
                kind,
            });
        }
    }
    ensure!(
        members.len() + commands.len() == names.children.len(),
        "unrepresented information register children"
    );
    ensure!(
        members.iter().any(|m| m.kind == MemberKind::Dimension),
        "information register without dimensions requires its own table-key contract"
    );
    let presentations = l::PRESENTATIONS
        .iter()
        .map(|&p| {
            (
                p,
                props
                    .child(p)
                    .map(|node| node.localized())
                    .unwrap_or_default(),
            )
        })
        .collect();
    Ok(InformationRegister {
        header,
        members,
        commands,
        slots,
        periodic,
        subordinate,
        slice_first: periodic && flag("EnableTotalsSliceFirst")?,
        slice_last: periodic && flag("EnableTotalsSliceLast")?,
        include_help: flag("IncludeHelpInContents")?,
        standard_commands: flag("UseStandardCommands")?,
        presentations,
    })
}

impl InformationRegister {
    fn physical_members(&self) -> impl Iterator<Item = &Member> {
        [
            MemberKind::Dimension,
            MemberKind::Resource,
            MemberKind::Attribute,
        ]
        .into_iter()
        .flat_map(|kind| self.members.iter().filter(move |m| m.kind == kind))
    }

    fn recorder<'a>(&self, created: &'a [Created]) -> Result<Option<&'a Created>> {
        let mut owners = Vec::new();
        for doc in created
            .iter()
            .filter(|doc| doc.kind == ObjectKind::Document)
        {
            if doc
                .facts
                .references("RegisterRecords")?
                .contains(&self.header.uuid)
            {
                owners.push(doc);
            }
        }
        match owners.as_slice() {
            [] if !self.subordinate => Ok(None),
            [doc] if self.subordinate => Ok(Some(*doc)),
            _ => anyhow::bail!(
                "information register recorder membership has no measured physical layout"
            ),
        }
    }
    pub(super) fn recorder_owner(&self, created: &[Created]) -> Result<Option<OwnerEntry>> {
        Ok(self.recorder(created)?.map(|doc| OwnerEntry {
            object: self.header.uuid.clone(),
            owners: vec![doc.uuid.clone()],
        }))
    }
    pub(super) fn allocation_count(&self) -> Option<usize> {
        1usize
            .checked_add(self.members.len())?
            .checked_add(usize::from(self.slice_first || self.slice_last))?
            .checked_add(usize::from(self.slice_first))?
            .checked_add(usize::from(self.slice_last))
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
        // Registry follows the stored collection order, not physical fields.
        for kind in [
            MemberKind::Resource,
            MemberKind::Attribute,
            MemberKind::Dimension,
        ] {
            for member in self.members.iter().filter(|m| m.kind == kind) {
                records.push(NewRecord {
                    uuid: member.header.uuid.clone(),
                    parent: self.header.uuid.clone(),
                    kind: initial_class(classes, kind.class())?,
                    name: member.header.name.clone(),
                    synonyms: super::escaped_synonyms(member.header.synonym.clone()),
                    flags: (0, 0),
                });
            }
        }
        for child in &self.commands {
            records.push(NewRecord {
                uuid: child.header.uuid.clone(),
                parent: self.header.uuid.clone(),
                kind: initial_class(classes, l::COMMAND_CLASS)?,
                name: child.header.name.clone(),
                synonyms: super::escaped_synonyms(child.header.synonym.clone()),
                flags: (0, 0),
            });
        }
        Ok(records)
    }
    pub(super) fn bind_common(&self, common: &CommonAttributes) -> Result<()> {
        ensure!(
            common
                .applying(&self.header.uuid)
                .iter()
                .all(|attribute| attribute.indexing == 0),
            "indexed information register common-attribute layout is not independently measured"
        );
        Ok(())
    }
    pub(super) fn allocate(&self, running: &mut Running, common: &CommonAttributes) -> Result<()> {
        running.allocate(&self.header.uuid, l::TABLE_KIND)?;
        for member in self.physical_members() {
            running.allocate(&member.header.uuid, "Fld")?;
        }
        super::physical::allocate_shared_fields(&self.header.uuid, running, common)?;
        if self.slice_first || self.slice_last {
            running.allocate(&self.header.uuid, l::OPTION_KIND)?;
        }
        if self.slice_last {
            running.allocate(&self.header.uuid, l::SLICE_LAST_KIND)?;
        }
        if self.slice_first {
            running.allocate(&self.header.uuid, l::SLICE_FIRST_KIND)?;
        }
        Ok(())
    }
    pub(super) fn append_names(&self, names: &DbNames, tables: &mut NamesTables) -> Result<()> {
        let number = names
            .number_of(&self.header.uuid, l::TABLE_KIND)
            .context("information register table name missing")?;
        let name = format!("{KIND}.{}", self.header.name);
        let russian_name = format!("{}.{}", l::RUSSIAN_KIND, self.header.name);
        tables.entries.push(NameEntry {
            name: name.clone(),
            russian_name: russian_name.clone(),
            object: self.header.uuid.clone(),
            a: 1,
            b: 0,
            table: Some(TableRef {
                sql: format!("{}{number}", l::TABLE_KIND),
                number,
                type_id: NIL_UUID.into(),
            }),
        });
        if self.periodic {
            for (suffix, ru, flag) in [
                (l::SLICE_FIRST_NAME, l::RUSSIAN_SLICE_FIRST, 2),
                (l::SLICE_LAST_NAME, l::RUSSIAN_SLICE_LAST, 3),
            ] {
                tables.entries.push(NameEntry {
                    name: format!("{name}.{suffix}"),
                    russian_name: format!("{russian_name}.{ru}"),
                    object: self.header.uuid.clone(),
                    a: flag,
                    b: 1,
                    table: None,
                });
            }
        }
        Ok(())
    }
    pub(super) fn resources(&self) -> impl Iterator<Item = &Member> {
        self.members
            .iter()
            .filter(|member| member.kind == MemberKind::Resource)
    }

    pub(super) fn append_tables(
        &self,
        names: &DbNames,
        refs: &RefTables,
        created: &[Created],
        common: &CommonAttributes,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<()> {
        let number = |kind| {
            names
                .number_of(&self.header.uuid, kind)
                .context("information register relation number missing")
        };
        let mut dimensions = Vec::new();
        let mut values = Vec::new();
        for member in self.physical_members() {
            let n = names
                .number_of(&member.header.uuid, "Fld")
                .context("information register member field missing")?;
            let types = pattern_types(&member.pattern, refs)
                .with_context(|| format!("information register member {}", member.header.name))?;
            let field = FieldEntry::new(&format!("Fld{n}"), false, types);
            if member.kind == MemberKind::Dimension {
                dimensions.push(field);
            } else {
                values.push(field);
            }
        }
        for attribute in common.applying(&self.header.uuid) {
            let number = names
                .number_of(&attribute.uuid, "Fld")
                .context("information register common attribute field missing")?;
            values.push(FieldEntry::new(
                &format!("Fld{number}"),
                false,
                attribute.types.clone(),
            ));
        }
        let recorder = self
            .recorder(created)?
            .map(|doc| {
                names
                    .number_of(&doc.uuid, DOCUMENT_KIND)
                    .context("information register recorder number missing")
            })
            .transpose()?;
        let numbers = InformationRegisterRelations {
            main: number(l::TABLE_KIND)?,
            options: (self.slice_first || self.slice_last)
                .then(|| number(l::OPTION_KIND))
                .transpose()?,
            last: self
                .slice_last
                .then(|| number(l::SLICE_LAST_KIND))
                .transpose()?,
            first: self
                .slice_first
                .then(|| number(l::SLICE_FIRST_KIND))
                .transpose()?,
        };
        for entry in
            information_register_entries(&numbers, self.periodic, recorder, &dimensions, &values)?
        {
            tables.extend(physical_tables(&TableView::new(&entry)?)?);
            schema.append_initial(entry)?;
        }
        Ok(())
    }
    pub(super) fn append_xdto(
        &self,
        created: &[Created],
        refs: &RefNames<'_>,
        common: &CommonAttributes,
        model: &mut XdtoModel,
    ) -> Result<()> {
        let mut properties = Vec::new();
        let mut keys = Vec::new();
        let mut names = BTreeSet::new();
        let mut unique = |name: &str| -> Result<()> {
            ensure!(
                names.insert(name.to_lowercase()),
                "duplicate information register XDTO property {name:?}"
            );
            Ok(())
        };
        if let Some(recorder) = self.recorder(created)? {
            unique("Recorder")?;
            unique("Active")?;
            let type_name = format!("DocumentRef.{}", recorder.facts.name);
            validate_registry_identity(&recorder.facts.name, &[])?;
            properties.push(reference_property("Recorder", &type_name, false));
            properties.push(primitive_property("Active", "xs:boolean", false));
            keys.push(reference_property("Recorder", &type_name, true));
        }
        if self.periodic {
            unique("Period")?;
            properties.push(primitive_property("Period", "xs:dateTime", false));
            keys.push(primitive_property("Period", "xs:dateTime", true));
        }
        for member in self.physical_members() {
            unique(&member.header.name)?;
            let property = |optional| {
                information_register_property(&member.header.name, &member.pattern, optional, refs)
            };
            properties.push(property(false)?);
            if member.kind == MemberKind::Dimension {
                keys.push(property(true)?);
            }
        }
        for attribute in common.applying(&self.header.uuid) {
            unique(&attribute.name)?;
            let property =
                information_register_property(&attribute.name, &attribute.pattern, false, refs)?;
            keys.push(property.clone());
            properties.push(property);
        }
        model.append_initial_information_register(&self.header.name, &properties, &keys)
    }
}

/// An ordinary Document.RegisterRecords declaration is only admitted when
/// the corresponding register is represented and owns that single recorder.
pub(super) fn bind_recorders(
    items: &[InformationRegister],
    accumulations: &[super::accumulation_registers::AccumulationRegister],
    accounting: &[super::accounting_registers::AccountingRegister],
    calculations: &[super::calculation_registers::Register],
    created: &[Created],
) -> Result<()> {
    let ids = items
        .iter()
        .map(|item| item.header.uuid.as_str())
        .chain(accumulations.iter().map(|item| item.header.uuid.as_str()))
        .chain(accounting.iter().map(|item| item.header.uuid.as_str()))
        .chain(calculations.iter().map(|item| item.header.uuid.as_str()))
        .collect::<BTreeSet<_>>();
    for doc in created
        .iter()
        .filter(|doc| doc.kind == ObjectKind::Document)
    {
        let references = doc.facts.references("RegisterRecords")?;
        let mut seen = BTreeSet::new();
        ensure!(
            references
                .iter()
                .all(|id| ids.contains(id.as_str()) && seen.insert(id)),
            "document recorder list has unrepresented or duplicate register"
        );
    }
    for register in items {
        register.recorder(created)?;
    }
    for register in accumulations {
        register.validate_recorders(created)?;
    }
    Ok(())
}

pub(super) fn append_caches(
    items: &[InformationRegister],
    root: &[Collection],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
    synonyms: &mut Synonyms,
    help: &mut Vec<HelpEntry>,
) -> Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let order = iteration_order(items.iter().map(|i| i.header.uuid.as_str()))?;
    sections.push(Section {
        class: l::CLASS.into(),
        entries: order
            .into_iter()
            .map(|id| {
                let item = items
                    .iter()
                    .find(|i| i.header.uuid == id)
                    .context("missing input information register")?;
                Ok(Entry {
                    object: id.into(),
                    types: item.slots.clone(),
                })
            })
            .collect::<Result<Vec<_>>>()?,
    });
    for item in items {
        sets.add_object(
            KIND,
            &item
                .slots
                .iter()
                .map(|s| (s.index, s.type_id.clone()))
                .collect::<Vec<_>>(),
        )?;
        help.push(HelpEntry {
            key: item.header.uuid.clone(),
            props: vec![(
                l::WRITE_MODE_PROPERTY.into(),
                Brace::List(vec![Brace::str("N"), Brace::flag(item.subordinate)]),
            )],
        });
        for (property, pairs) in &item.presentations {
            if !pairs.is_empty() {
                synonyms.add_initial_object(
                    property,
                    &item.header.uuid,
                    pairs,
                    root,
                    &kind_of_class,
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_publication_refuses_a_storage_reference_even_with_default_use() -> Result<()> {
        for mode in [
            "",
            "<BinaryDataStorageLocationUse>DontUse</BinaryDataStorageLocationUse>",
        ] {
            let check = |reference: &str| -> Result<()> {
                let xml =
                    format!("<Resource><Properties>{mode}{reference}</Properties></Resource>");
                let doc = MetadataXml::parse(xml.as_bytes())?;
                validate_binary_storage(doc.object()?)
            };
            check("")?;
            check("<BinaryDataStorageLocationUseField/>")?;
            let error = check(
                "<BinaryDataStorageLocationUseField>InformationRegister.Other</BinaryDataStorageLocationUseField>",
            )
            .unwrap_err()
            .to_string();
            assert!(error.contains("BinaryDataStorageLocationUseField"));
        }
        Ok(())
    }
}
