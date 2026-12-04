//! Verified information-register metadata, physical tables and initial caches.
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, ObjectXml,
    common::{CommonCommand, Header, Localized, validate_registry_identity},
    export::ObjectNames,
    registers::owned_forms as register_forms,
    types::{object_uuid, type_pattern},
    xml::MetadataXml,
    xml_names::is_ncname,
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID},
    schema::{
        DbSchema, FieldEntry, InformationRegisterRelations, PhysicalTable, TableView,
        information_register_entries, information_register_layout as l, physical_tables,
    },
    service_cache::{DOCUMENT_KIND, FORM_KIND, TYPE_SET_ORDER},
};
use std::{collections::BTreeSet, path::Path};
use uuid::Uuid;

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
            xdto_types::{RefNames, XdtoModel, attribute_property, primitive_property},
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
use l::MemberKind;

fn register_property(
    name: &str,
    pattern: &Brace,
    optional: bool,
    refs: &RefNames,
) -> Result<String> {
    if let Some([_, item]) = pattern.as_list()
        && let Some([tag]) = item.as_list()
        && tag.as_str() == Some(l::BINARY_PATTERN_TAG)
    {
        ensure!(
            is_ncname(name),
            "information register binary member does not have an XML NCName"
        );
        return Ok(primitive_property(name, "xs:base64Binary", optional));
    }
    attribute_property(name, pattern, optional, refs)
}

pub(super) struct Member {
    pub header: Header,
    pub pattern: Brace,
    kind: MemberKind,
}

pub(super) struct InformationRegister {
    pub header: Header,
    pub members: Vec<Member>,
    pub commands: Vec<CommonCommand>,
    pub generated_identities: BTreeSet<Uuid>,
    slots: Vec<TypeSlot>,
    periodic: bool,
    subordinate: bool,
    slice_first: bool,
    slice_last: bool,
    include_help: bool,
    standard_commands: bool,
    presentations: Vec<(&'static str, Localized)>,
}

pub(super) fn decode(
    xml: &[u8],
    header: Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
    path: &Path,
    form_ids: &[String],
) -> Result<InformationRegister> {
    ensure!(
        names.uuid == header.uuid && names.type_definition.is_none(),
        "invalid information register descriptor identity"
    );
    let doc = MetadataXml::parse(xml)?;
    let object = doc.object()?;
    let props = object
        .child("Properties")
        .context("information register properties")?;
    let periodic = match props.child_text("InformationRegisterPeriodicity") {
        Some(l::NONPERIODIC) => false,
        Some(value) if l::PERIODIC.contains(&value) => true,
        _ => anyhow::bail!("information register periodicity is not a measured schema family"),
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
    ensure!(
        register_forms::references_empty(KIND, props)?,
        "information register form references require their own service contract"
    );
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
    let mut generated_identities = BTreeSet::new();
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
            ensure!(
                crate::text::is_uuid_text(value),
                "invalid information register generated UUID spelling"
            );
            let id = Uuid::parse_str(value)?;
            ensure!(
                !id.is_nil()
                    && generated_identities.insert(id)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| !reserved.eq_ignore_ascii_case(value)),
                "information register generated identity is invalid or aliased"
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
    let mut forms = Vec::new();
    if let Some(children) = object.child("ChildObjects") {
        for child in &children.children {
            if child.name == FORM_KIND {
                ensure!(
                    child.children.is_empty()
                        && child.attrs.is_empty()
                        && !child.text.trim().is_empty(),
                    "invalid separate information register Form declaration"
                );
                forms.push(object_uuid(
                    &format!(
                        "{KIND}.{}.{}.{name}",
                        header.name,
                        FORM_KIND,
                        name = child.text.trim()
                    ),
                    compiler,
                )?);
                continue;
            }
            let p = child
                .child("Properties")
                .context("information register member properties")?;
            let member = super::restore_projected_header(Header::from_properties(
                child
                    .attr("uuid")
                    .context("information register member identity")?,
                p,
            ));
            validate_registry_identity(&member.name, &member.synonym)?;
            ensure!(
                unique_names.insert(member.name.to_lowercase()),
                "duplicate information register member name"
            );
            let full = format!("{KIND}.{}.{}.{}", header.name, child.name, member.name);
            ensure!(
                names.children.contains(&(full, member.uuid.clone())),
                "information register member has no declared owner"
            );
            if child.name == l::COMMAND_XML {
                ensure!(p.child_text("Group").is_some_and(|reference| !reference.trim().starts_with(ibcmd_restructure::service_cache::command_service_cache::EXPLICIT_UUID_REFERENCE_PREFIX)), "information register command has unresolved group");
                let mut command = CommonCommand::from_xml(
                    &ObjectXml {
                        element: child,
                        kind: l::COMMAND_XML,
                        uuid: member.uuid.clone(),
                        name: member.name.clone(),
                        path,
                    },
                    compiler,
                )?;
                command.header = super::restore_projected_header(command.header);
                super::command_groups::validate_picture_identity(&command.picture)?;
                commands.push(command);
                continue;
            }
            let kind = MemberKind::from_xml(&child.name)
                .context("unmeasured information register member class")?;
            ensure!(
                p.child_text("Indexing") == Some(l::NO_INDEX),
                "indexed information register member requires a separate measured layout"
            );
            if kind == MemberKind::Dimension {
                ensure!(
                    p.child_text("Master")
                        .and_then(|value| value.parse::<bool>().ok())
                        == Some(false),
                    "master information register dimension requires its own physical contract"
                );
            } else {
                ensure!(
                    p.child_text("BinaryDataStorageLocationUse")
                        .is_none_or(|v| v == l::DEFAULT_BINARY_LOCATION),
                    "unmeasured information register binary storage location"
                );
            }
            members.push(Member {
                header: member,
                pattern: type_pattern(p.child("Type"), compiler)?,
                kind,
            });
        }
    }
    ensure!(
        forms == form_ids,
        "information register Form declarations differ from the separately bound cohort"
    );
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
        .map(|&prop| {
            (
                prop,
                super::restore_projected_localized(
                    props
                        .child(prop)
                        .map(|node| node.localized())
                        .unwrap_or_default(),
                ),
            )
        })
        .collect();
    Ok(InformationRegister {
        header,
        members,
        commands,
        generated_identities,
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
    fn dimensions(&self) -> impl Iterator<Item = &Member> {
        self.members
            .iter()
            .filter(|m| m.kind == MemberKind::Dimension)
    }
    fn physical_members(&self) -> impl Iterator<Item = &Member> {
        self.dimensions()
            .chain(
                self.members
                    .iter()
                    .filter(|m| m.kind == MemberKind::Resource),
            )
            .chain(
                self.members
                    .iter()
                    .filter(|m| m.kind == MemberKind::Attribute),
            )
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
    pub(super) fn bind(&self, created: &[Created], common: &CommonAttributes) -> Result<()> {
        self.recorder(created)?;
        ensure!(
            common
                .applying(&self.header.uuid)
                .iter()
                .all(|attribute| attribute.indexing == 0),
            "indexed information register common-attribute layout is not independently measured"
        );
        Ok(())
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
        owned: &super::owned_forms::InitialOwnedForms,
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
        // Registry follows descriptor group order, not physical field order.
        for kind in [
            MemberKind::Resource,
            MemberKind::Attribute,
            MemberKind::Dimension,
        ] {
            for child in self.members.iter().filter(|m| m.kind == kind) {
                records.push(NewRecord {
                    uuid: child.header.uuid.clone(),
                    parent: self.header.uuid.clone(),
                    kind: initial_class(classes, kind.class())?,
                    name: child.header.name.clone(),
                    synonyms: super::escaped_synonyms(child.header.synonym.clone()),
                    flags: (0, 0),
                });
            }
        }
        records.extend(owned.records_for_parent(&self.header.uuid, classes)?);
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
    pub(super) fn allocate(&self, running: &mut Running, common: &CommonAttributes) -> Result<()> {
        running.allocate(&self.header.uuid, l::TABLE_KIND)?;
        for member in self.physical_members() {
            running.allocate(&member.header.uuid, "Fld")?;
        }
        for attribute in common.applying(&self.header.uuid) {
            if running
                .names_after
                .number_of(&attribute.uuid, "Fld")
                .is_none()
            {
                running.allocate(&attribute.uuid, "Fld")?;
            }
        }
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
        for m in self.physical_members() {
            let n = names
                .number_of(&m.header.uuid, "Fld")
                .context("information register member field missing")?;
            let field = FieldEntry::new(
                &format!("Fld{n}"),
                false,
                attribute_pattern_types(&m.header.name, &m.pattern, refs)?,
            );
            if m.kind == MemberKind::Dimension {
                verify_index_key(&field, &m.header.name, "information register dimension")?;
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
                attribute_pattern_types(&attribute.name, &attribute.pattern, refs)?,
            ));
        }
        let recorder = self
            .recorder(created)?
            .map(|doc| {
                names
                    .number_of(&doc.uuid, DOCUMENT_KIND)
                    .context("information register recorder table missing")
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
    pub(super) fn boolean_store(&self, location: &str, refs: &RefTables) -> Result<Option<bool>> {
        let Some(m) = self
            .members
            .iter()
            .find(|m| m.header.uuid == location && m.kind == MemberKind::Resource)
        else {
            return Ok(None);
        };
        let types = attribute_pattern_types(&m.header.name, &m.pattern, refs)?;
        let field = FieldEntry::new("Value", false, types);
        let columns = ibcmd_restructure::schema::field_columns(&field)?;
        Ok(Some(
            matches!(columns.as_slice(),[column] if column.sql_type==ibcmd_restructure::schema::SqlType::Boolean),
        ))
    }
    pub(super) fn append_xdto(
        &self,
        created: &[Created],
        tables: &RefTables,
        refs: &RefNames,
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
        if self.periodic {
            unique("Period")?;
        }
        if self.subordinate {
            unique("Recorder")?;
            unique("Active")?;
        }
        for m in self.physical_members() {
            unique(&m.header.name)?;
            let pattern = tables.expanded_pattern(&m.pattern)?;
            properties.push(register_property(&m.header.name, &pattern, false, refs)?);
            if m.kind == MemberKind::Dimension {
                keys.push(register_property(&m.header.name, &pattern, true, refs)?);
            }
        }
        for attribute in common.applying(&self.header.uuid) {
            unique(&attribute.name)?;
            let property = register_property(
                &attribute.name,
                &tables.expanded_pattern(&attribute.pattern)?,
                false,
                refs,
            )?;
            keys.push(property.clone());
            properties.push(property);
        }
        model.append_initial_information_register(
            &self.header.name,
            self.periodic,
            self.recorder(created)?.map(|doc| doc.facts.name.as_str()),
            &properties,
            &keys,
        )
    }
}

pub(super) fn append_caches(
    items: &[InformationRegister],
    collections: &[Collection],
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
            .map(|id| Entry {
                object: id.into(),
                types: items
                    .iter()
                    .find(|i| i.header.uuid == id)
                    .expect("input information register")
                    .slots
                    .clone(),
            })
            .collect(),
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
        for (prop, pairs) in &item.presentations {
            if !pairs.is_empty() {
                synonyms.add_initial_object(
                    prop,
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
