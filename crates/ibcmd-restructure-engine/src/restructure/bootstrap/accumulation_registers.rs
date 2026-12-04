//! First-publication accumulation register descriptors and initial consequences.
use crate::{
    restructure::{
        caches::{
            names_tables::{Entry as NameEntry, NamesTables, TableRef},
            order::iteration_order,
            owner_map::Entry as OwnerEntry,
            registry::initial_class,
            root::{Collection, kind_of_class},
            synonyms::Synonyms,
            type_index::{Entry, Section, TypeSlot},
            type_sets::TypeSets,
            xdto_types::{RefNames, XdtoModel, attribute_property},
        },
        common::CommonAttributes,
        create::{Context as PhysicalContext, Created},
        entry::{RefTables, attribute_pattern_types, verify_index_key},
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
    registers::owned_forms as register_forms,
    types::type_pattern,
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::{Brace, NIL_UUID},
    initial::{InitialDateTime, InitialTableRows, InitialValue},
    schema::{
        AccumulationAggregateRelations, AccumulationRegisterRelations, DbSchema, FieldEntry,
        PhysicalTable, TableView, accumulation_option_entry, accumulation_register_entries,
        accumulation_register_layout as l, physical_tables,
    },
    service_cache::{DOCUMENT_KIND, FORM_KIND, TYPE_SET_ORDER},
};
use std::collections::BTreeSet;
use uuid::Uuid;

pub(super) const KIND: &str = l::KIND;
use l::{MemberIndex, MemberKind};

pub(super) struct Member {
    pub header: Header,
    pub pattern: Brace,
    kind: MemberKind,
    index: MemberIndex,
    use_in_totals: bool,
}

pub(super) struct AccumulationRegister {
    pub header: Header,
    pub members: Vec<Member>,
    pub generated_identities: BTreeSet<Uuid>,
    slots: Vec<TypeSlot>,
    balance: bool,
    splitting: bool,
    include_help: bool,
    standard_commands: bool,
    presentations: Vec<(&'static str, Localized)>,
}

pub(super) fn decode(
    xml: &[u8],
    header: Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
    form_ids: &[String],
) -> Result<AccumulationRegister> {
    ensure!(
        names.uuid == header.uuid && names.type_definition.is_none(),
        "invalid accumulation register descriptor identity"
    );
    let doc = MetadataXml::parse(xml)?;
    let object = doc.object()?;
    let props = object
        .child("Properties")
        .context("accumulation register properties")?;
    let balance = match props.child_text("RegisterType") {
        Some(l::BALANCE) => true,
        Some(l::TURNOVERS) => false,
        _ => anyhow::bail!("unknown accumulation register kind"),
    };
    let flag = |name: &str| -> Result<bool> {
        props
            .child_text(name)
            .context("missing accumulation register flag")?
            .parse()
            .with_context(|| format!("invalid accumulation register {name}"))
    };
    let splitting = flag("EnableTotalsSplitting")?;
    ensure!(
        !splitting || balance,
        "turnover register splitting has no measured schema contract"
    );
    ensure!(
        props.child_text("FullTextSearch") == Some(l::UNUSED),
        "accumulation register full-text search has no measured service contract"
    );
    ensure!(
        register_forms::unmeasured_references_empty(KIND, props)?,
        "accumulation register form references require a separate service contract"
    );
    let mut slots = Vec::new();
    let mut generated_identities = BTreeSet::new();
    ensure!(
        names.types.len() == l::SOURCE_TYPE_SLOTS.len(),
        "accumulation register generated type count differs"
    );
    for (generated, (category, index)) in names.types.iter().zip(l::SOURCE_TYPE_SLOTS) {
        ensure!(
            &generated.category == category,
            "accumulation register generated type order differs"
        );
        for value in [&generated.type_id, &generated.value_id] {
            ensure!(
                crate::text::is_uuid_text(value),
                "invalid accumulation register generated UUID spelling"
            );
            let id = Uuid::parse_str(value)?;
            ensure!(
                !id.is_nil()
                    && generated_identities.insert(id)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| !reserved.eq_ignore_ascii_case(value)),
                "invalid or aliased accumulation register generated identity"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: *index,
        });
    }
    let mut members = Vec::new();
    let mut unique_names = BTreeSet::new();
    let mut forms = Vec::new();
    if let Some(children) = object.child("ChildObjects") {
        for child in &children.children {
            if child.name == FORM_KIND {
                forms.push(register_forms::source_member_identity(
                    KIND,
                    &header.name,
                    child,
                    compiler,
                )?);
                continue;
            }
            let kind = MemberKind::from_xml(&child.name)
                .context("unmeasured accumulation register member class")?;
            let p = child
                .child("Properties")
                .context("accumulation register member properties")?;
            let member = super::restore_projected_header(Header::from_properties(
                child
                    .attr("uuid")
                    .context("accumulation register member identity")?,
                p,
            ));
            validate_registry_identity(&member.name, &member.synonym)?;
            ensure!(
                unique_names.insert(member.name.to_lowercase()),
                "duplicate accumulation register member name"
            );
            let full = format!("{KIND}.{}.{}.{}", header.name, child.name, member.name);
            ensure!(
                names.children.contains(&(full, member.uuid.clone())),
                "accumulation register member has no declared owner"
            );
            let index = match kind {
                MemberKind::Resource => MemberIndex::None,
                _ => MemberIndex::from_xml(
                    p.child_text("Indexing")
                        .context("missing accumulation register indexing")?,
                )
                .context("invalid accumulation register index declaration")?,
            };
            let use_in_totals = if kind == MemberKind::Dimension {
                ensure!(
                    p.child_text("Master")
                        .is_none_or(|v| v.parse::<bool>().ok() == Some(false)),
                    "master accumulation register dimension has no measured physical contract"
                );
                p.child_text("UseInTotals")
                    .context("missing accumulation register totals dimension flag")?
                    .parse()
                    .context("invalid accumulation register totals dimension flag")?
            } else {
                false
            };
            ensure!(
                p.child_text("BinaryDataStorageLocationUse")
                    .is_none_or(|v| v == l::UNUSED),
                "unmeasured accumulation register binary storage location"
            );
            members.push(Member {
                header: member,
                pattern: type_pattern(p.child("Type"), compiler)?,
                kind,
                index,
                use_in_totals,
            });
        }
    }
    ensure!(
        forms == form_ids,
        "accumulation register Form declarations differ from the separately bound cohort"
    );
    ensure!(
        members.len() == names.children.len(),
        "unrepresented accumulation register children"
    );
    ensure!(
        balance
            || members
                .iter()
                .filter(|m| m.kind == MemberKind::Dimension)
                .count()
                <= l::MAX_AGGREGATE_DIMENSIONS,
        "too many aggregate dimensions"
    );
    ensure!(
        !splitting || members.iter().all(|m| m.index != MemberIndex::Plain),
        "indexed totals-splitting combination is not measured"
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
    Ok(AccumulationRegister {
        header,
        members,
        generated_identities,
        slots,
        balance,
        splitting,
        include_help: flag("IncludeHelpInContents")?,
        standard_commands: flag("UseStandardCommands")?,
        presentations,
    })
}

impl AccumulationRegister {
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
    fn recorders<'a>(&self, created: &'a [Created]) -> Result<Vec<&'a Created>> {
        let mut result = Vec::new();
        for doc in created
            .iter()
            .filter(|doc| doc.kind == ObjectKind::Document)
        {
            if doc
                .facts
                .references("RegisterRecords")?
                .contains(&self.header.uuid)
            {
                result.push(doc);
            }
        }
        ensure!(
            !result.is_empty(),
            "accumulation register has no declared recorder"
        );
        Ok(result)
    }
    pub(super) fn bind(&self, created: &[Created], common: &CommonAttributes) -> Result<()> {
        self.recorders(created)?;
        ensure!(
            !self.splitting
                || common
                    .applying(&self.header.uuid)
                    .iter()
                    .all(|attribute| attribute.indexing != 1),
            "shared-indexed totals-splitting combination is not measured"
        );
        Ok(())
    }
    pub(super) fn recorder_owner(&self, created: &[Created]) -> Result<OwnerEntry> {
        Ok(OwnerEntry {
            object: self.header.uuid.clone(),
            owners: self
                .recorders(created)?
                .into_iter()
                .map(|doc| doc.uuid.clone())
                .collect(),
        })
    }
    fn has_totals(&self) -> bool {
        self.balance || self.dimensions().any(|m| m.use_in_totals)
    }
    pub(super) fn turnover(&self) -> bool {
        !self.balance
    }
    pub(super) fn allocation_count(&self) -> Option<usize> {
        2usize
            .checked_add(self.members.len())?
            .checked_add(
                self.members
                    .iter()
                    .filter(|m| m.index == MemberIndex::Plain)
                    .count(),
            )?
            .checked_add(usize::from(self.has_totals()))?
            .checked_add(if self.balance {
                0
            } else {
                5usize.checked_add(self.dimensions().count())?
            })
    }
    pub(super) fn records(
        &self,
        classes: &mut Vec<String>,
        configuration: &str,
        owned: &super::owned_forms::InitialOwnedForms,
    ) -> Result<Vec<NewRecord>> {
        let mut result = vec![NewRecord {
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
        for kind in [
            MemberKind::Resource,
            MemberKind::Attribute,
            MemberKind::Dimension,
        ] {
            for child in self.members.iter().filter(|m| m.kind == kind) {
                result.push(NewRecord {
                    uuid: child.header.uuid.clone(),
                    parent: self.header.uuid.clone(),
                    kind: initial_class(classes, kind.class())?,
                    name: child.header.name.clone(),
                    synonyms: super::escaped_synonyms(child.header.synonym.clone()),
                    flags: (0, 0),
                });
            }
        }
        result.extend(owned.records_for_parent(&self.header.uuid, classes)?);
        Ok(result)
    }
    fn totals_kind(&self) -> &'static str {
        if self.balance {
            l::BALANCE_TOTALS_KIND
        } else {
            l::TURNOVER_TOTALS_KIND
        }
    }
    pub(super) fn allocate(&self, running: &mut Running, common: &CommonAttributes) -> Result<()> {
        let owner = &self.header.uuid;
        running.allocate(owner, l::TABLE_KIND)?;
        for member in self.physical_members() {
            running.allocate(&member.header.uuid, "Fld")?;
        }
        for attribute in common.applying(owner) {
            if running
                .names_after
                .number_of(&attribute.uuid, "Fld")
                .is_none()
            {
                running.allocate(&attribute.uuid, "Fld")?;
            }
        }
        for member in self.physical_members() {
            if member.index == MemberIndex::Plain {
                running.allocate(
                    &member.header.uuid,
                    if member.kind == MemberKind::Dimension {
                        l::DIMENSION_INDEX
                    } else {
                        l::PROPERTY_INDEX
                    },
                )?;
            }
        }
        for attribute in common.applying(owner) {
            if attribute.indexing == 1
                && running
                    .names_after
                    .number_of(&attribute.uuid, l::PROPERTY_INDEX)
                    .is_none()
            {
                running.allocate(&attribute.uuid, l::PROPERTY_INDEX)?;
            }
        }
        if self.has_totals() {
            running.allocate(owner, self.totals_kind())?;
        }
        if !self.balance {
            if running
                .names_after
                .number_of(NIL_UUID, l::AGG_DIMS_KIND)
                .is_none()
            {
                running.allocate(NIL_UUID, l::AGG_DIMS_KIND)?;
            }
            for kind in [l::AGG_GRID_KIND, l::AGG_OPT_KIND] {
                running.allocate(owner, kind)?;
            }
            for (ordinal, _) in self.dimensions().enumerate() {
                running.allocate(owner, &l::dictionary_kind(ordinal))?;
            }
            for kind in [l::DELTA_KIND, l::BUFFER_KIND, l::STATE_KIND] {
                running.allocate(owner, kind)?;
            }
        }
        Ok(())
    }
    pub(super) fn allocate_option(&self, running: &mut Running) -> Result<()> {
        running.allocate(&self.header.uuid, l::OPTION_KIND)?;
        Ok(())
    }
    pub(super) fn append_names(&self, names: &DbNames, tables: &mut NamesTables) -> Result<()> {
        let number = names
            .number_of(&self.header.uuid, l::TABLE_KIND)
            .context("accumulation register table missing")?;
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
        for &(suffix, ru, flag) in l::VIRTUAL_TABLES
            .iter()
            .take(if self.balance { 3 } else { 1 })
        {
            tables.entries.push(NameEntry {
                name: format!("{name}.{suffix}"),
                russian_name: format!("{russian_name}.{ru}"),
                object: self.header.uuid.clone(),
                a: flag,
                b: 1,
                table: None,
            });
        }
        Ok(())
    }
    pub(super) fn append_tables(
        &self,
        names: &DbNames,
        context: &PhysicalContext,
        created: &[Created],
        first_turnover: bool,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
    ) -> Result<()> {
        let refs = &context.refs;
        let common = &context.common;
        let number = |kind: &str| {
            names
                .number_of(&self.header.uuid, kind)
                .context("accumulation register relation number missing")
        };
        let mut dims = Vec::new();
        let mut resources = Vec::new();
        let mut properties = Vec::new();
        for member in self.physical_members() {
            let n = names
                .number_of(&member.header.uuid, "Fld")
                .context("accumulation register member field missing")?;
            let field = FieldEntry::new(
                &format!("Fld{n}"),
                false,
                attribute_pattern_types(&member.header.name, &member.pattern, refs)?,
            );
            let index = if member.index == MemberIndex::Plain {
                verify_index_key(&field, &member.header.name, "accumulation register member")?;
                Some(
                    names
                        .number_of(
                            &member.header.uuid,
                            if member.kind == MemberKind::Dimension {
                                l::DIMENSION_INDEX
                            } else {
                                l::PROPERTY_INDEX
                            },
                        )
                        .context("accumulation register member index missing")?,
                )
            } else {
                None
            };
            match member.kind {
                MemberKind::Dimension => {
                    verify_index_key(
                        &field,
                        &member.header.name,
                        "accumulation register totals or aggregate dimension",
                    )?;
                    dims.push((field, member.use_in_totals, index));
                }
                MemberKind::Resource => resources.push(field),
                MemberKind::Attribute => properties.push((field, index)),
            }
        }
        for attr in common.applying(&self.header.uuid) {
            let n = names
                .number_of(&attr.uuid, "Fld")
                .context("accumulation register shared field missing")?;
            let f = FieldEntry::new(
                &format!("Fld{n}"),
                false,
                attribute_pattern_types(&attr.name, &attr.pattern, refs)?,
            );
            let index = if attr.indexing == 1 {
                verify_index_key(&f, &attr.name, "accumulation register shared member")?;
                Some(
                    names
                        .number_of(&attr.uuid, l::PROPERTY_INDEX)
                        .context("accumulation register shared index missing")?,
                )
            } else {
                None
            };
            properties.push((f, index));
        }
        let aggregates = if self.balance {
            None
        } else {
            Some(AccumulationAggregateRelations {
                dimensions: first_turnover
                    .then(|| {
                        names
                            .number_of(NIL_UUID, l::AGG_DIMS_KIND)
                            .context("global aggregate dimensions table missing")
                    })
                    .transpose()?,
                grid: number(l::AGG_GRID_KIND)?,
                options: number(l::AGG_OPT_KIND)?,
                dictionaries: self
                    .dimensions()
                    .enumerate()
                    .map(|(ordinal, _)| number(&l::dictionary_kind(ordinal)))
                    .collect::<Result<_>>()?,
                delta: number(l::DELTA_KIND)?,
                buffer: number(l::BUFFER_KIND)?,
                state: number(l::STATE_KIND)?,
            })
        };
        let numbers = AccumulationRegisterRelations {
            main: number(l::TABLE_KIND)?,
            totals: self
                .has_totals()
                .then(|| number(self.totals_kind()))
                .transpose()?,
            aggregates,
        };
        let recorders = self
            .recorders(created)?
            .iter()
            .map(|doc| {
                names
                    .number_of(&doc.uuid, DOCUMENT_KIND)
                    .context("accumulation recorder table missing")
            })
            .collect::<Result<Vec<_>>>()?;
        for entry in accumulation_register_entries(
            &numbers,
            self.balance,
            self.splitting,
            &recorders,
            &dims,
            &resources,
            &properties,
        )? {
            tables.extend(physical_tables(&TableView::new(&entry)?)?);
            schema.append_initial(entry)?;
        }
        Ok(())
    }
    pub(super) fn append_option(
        &self,
        names: &DbNames,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
        seeds: &mut Vec<InitialTableRows>,
    ) -> Result<()> {
        let n = names
            .number_of(&self.header.uuid, l::OPTION_KIND)
            .context("accumulation register option missing")?;
        let entry = accumulation_option_entry(n)?;
        let physical = physical_tables(&TableView::new(&entry)?)?;
        if self.splitting {
            let [table] = physical.as_slice() else {
                anyhow::bail!("accumulation option is not one physical table");
            };
            let row = vec![
                InitialValue::Binary16(Uuid::parse_str(&self.header.uuid)?.to_bytes_le()),
                InitialValue::EmptyDateTime,
                InitialValue::Boolean(true),
                InitialValue::UnsignedDecimal(9),
                InitialValue::UnsignedDecimal(1),
                InitialValue::UnsignedDecimal(0),
                InitialValue::LogicalDateTime(InitialDateTime::new(l::SPLIT_MIN_PERIOD)?),
                InitialValue::Boolean(true),
                InitialValue::EmptyDateTime,
            ];
            seeds.push(InitialTableRows::new(table, vec![row])?);
        }
        tables.extend(physical);
        schema.append_initial(entry)?;
        Ok(())
    }
    pub(super) fn append_xdto(
        &self,
        created: &[Created],
        tables: &RefTables,
        refs: &RefNames,
        common: &CommonAttributes,
        model: &mut XdtoModel,
    ) -> Result<()> {
        let mut seen = BTreeSet::from([
            "recorder".to_owned(),
            "period".to_owned(),
            "active".to_owned(),
            "linenumber".to_owned(),
        ]);
        if self.balance {
            seen.insert("recordtype".into());
        }
        let mut properties = Vec::new();
        for (name, pattern) in self
            .physical_members()
            .map(|m| (&m.header.name, &m.pattern))
            .chain(
                common
                    .applying(&self.header.uuid)
                    .into_iter()
                    .map(|attr| (&attr.name, &attr.pattern)),
            )
        {
            ensure!(
                seen.insert(name.to_lowercase()),
                "duplicate accumulation register XDTO property"
            );
            properties.push(attribute_property(
                name,
                &tables.expanded_pattern(pattern)?,
                false,
                refs,
            )?);
        }
        let recorders = self.recorders(created)?;
        model.append_initial_accumulation_register(
            &self.header.name,
            self.balance,
            if let [doc] = recorders.as_slice() {
                Some(doc.facts.name.as_str())
            } else {
                None
            },
            &properties,
        )
    }
}

pub(super) fn append_caches(
    items: &[AccumulationRegister],
    collections: &[Collection],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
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
            .map(|id| Entry {
                object: id.into(),
                types: items
                    .iter()
                    .find(|item| item.header.uuid == id)
                    .expect("input register")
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
