//! Initial first-publication process/task metadata graph and relations.
use crate::{
    restructure::{
        caches::{
            facts::ObjectFacts,
            help_props::{Entry as HelpEntry, initial_ref_type_property},
            members::{Members, SectionMember},
            names_tables::{NamesTables, NewTable, business_process_point_entry},
            order::iteration_order,
            registry::initial_class,
            root::{Collection, kind_of_class},
            synonyms::Synonyms,
            type_index::{Entry, Section, TypeSlot},
            type_sets::TypeSets,
            xdto_types::{
                Family, InitialObject, RefNames, attribute_property, primitive_property,
                reference_property,
            },
        },
        common::CommonAttributes,
        create::Context as PhysicalContext,
        entry::{pattern_types, verify_index_key},
        names::DbNames,
        plan::Running,
    },
    si::NewRecord,
};
use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext,
    bodies_flowchart::{ProcessFlowchart, process_flowchart_route},
    common::{Header, Localized, validate_registry_identity},
    export::ObjectNames,
    native_text,
    types::{METADATA_OBJECT_REF_TYPE, type_pattern},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::Brace,
    configuration_service::inflate_complete_row,
    initial::{InitialTableRows, InitialValue},
    schema::{
        DbSchema, FieldEntry, PhysicalTable, TableView, TaskShape, business_process_entries,
        business_task_layout as l, physical_tables, task_entry,
    },
    service_cache::{TABULAR_SECTION_TAG, TYPE_PATTERN_CLASS, TYPE_SET_ORDER},
};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Process,
    Task,
}
impl Kind {
    fn from_kind(kind: &str) -> Option<Self> {
        match kind {
            l::BUSINESS_PROCESS => Some(Self::Process),
            l::TASK => Some(Self::Task),
            _ => None,
        }
    }
    fn class(self) -> &'static str {
        match self {
            Self::Process => l::PROCESS_CLASS,
            Self::Task => l::TASK_CLASS,
        }
    }
    fn kind(self) -> &'static str {
        match self {
            Self::Process => l::BUSINESS_PROCESS,
            Self::Task => l::TASK,
        }
    }
    fn table(self) -> &'static str {
        match self {
            Self::Process => l::PROCESS_TABLE,
            Self::Task => l::TASK_TABLE,
        }
    }
}
pub(super) fn admitted(kind: &str) -> bool {
    Kind::from_kind(kind).is_some()
}
// HeadTask accepts the complete configuration's task reference domain,
// not just the task this process creates. A single available task type
// is monomorphic; an additional unrelated task makes it composite.
fn singleton_task(owners: &[Owner]) -> Option<&Owner> {
    let mut tasks = owners.iter().filter(|owner| owner.kind == Kind::Task);
    let first = tasks.next()?;
    tasks.next().is_none().then_some(first)
}
pub(super) struct Address {
    header: Header,
    pattern: Brace,
}
pub(super) struct Owner {
    pub header: Header,
    pub facts: ObjectFacts,
    pub reserved_ids: Vec<Uuid>,
    kind: Kind,
    slots: Vec<TypeSlot>,
    number_length: u32,
    variable: bool,
    description_length: u32,
    task: Option<String>,
    addresses: Vec<Address>,
    pub(super) members: Option<Members>,
    flowchart: Option<ProcessFlowchart>,
    include_help: bool,
    standard_commands: bool,
    presentations: Vec<(&'static str, Localized)>,
}

/// The first-publication services carry stored display text. XML decoding
/// normalizes line endings, so restore the native format with the same
/// idempotent conversion used by the descriptor compiler.
fn native_localized(mut pairs: Localized) -> Localized {
    for (_, value) in &mut pairs {
        *value = native_text(value);
    }
    pairs
}

pub(super) fn decode(
    kind: &str,
    tree: &Brace,
    xml: &[u8],
    mut header: Header,
    names: ObjectNames,
    compiler: &DescriptorContext,
    staged: &BTreeMap<String, &Vec<u8>>,
) -> Result<Owner> {
    let facts = ObjectFacts::parse(kind, tree)?;
    let kind = Kind::from_kind(kind).context("unknown business process/task family")?;
    ensure!(
        names.uuid == header.uuid && facts.uuid == header.uuid && names.type_definition.is_none(),
        "invalid process/task descriptor identity"
    );
    header.synonym = native_localized(header.synonym);
    let doc = MetadataXml::parse(xml)?;
    let object = doc.object()?;
    let props = object
        .child("Properties")
        .context("process/task properties")?;
    let flag = |name: &str| -> Result<bool> {
        props
            .child_text(name)
            .context("missing process/task flag")?
            .parse()
            .context("invalid process/task flag")
    };
    let positive = |name: &str| -> Result<u32> {
        let value = props
            .child_text(name)
            .context("missing process/task length")?
            .parse::<u32>()?;
        ensure!(
            value > 0 && value < 0x8000_0000,
            "invalid process/task length"
        );
        Ok(value)
    };
    ensure!(
        props.child_text("NumberType") == Some(l::STRING_NUMBER),
        "unmeasured process/task number type"
    );
    let variable = match props.child_text("NumberAllowedLength") {
        Some(l::VARIABLE) => true,
        Some(l::FIXED) if kind == Kind::Task => false,
        _ => anyhow::bail!("unmeasured process/task number length policy"),
    };
    let number_length = positive("NumberLength")?;
    ensure!(
        props.child_text("DataHistory") == Some(l::DONT_USE),
        "unmeasured process/task data history"
    );
    // The shared owned-form service planner binds the schema-named
    // default/auxiliary references to this exact owner and separate Form
    // census. Physical task identities and relations stay independent.
    let (task, description_length) = if kind == Kind::Process {
        ensure!(
            props.child_text("NumberPeriodicity") == Some(l::NONPERIODICAL),
            "unmeasured business process number periodicity"
        );
        let target = props
            .child_text("Task")
            .context("business process Task missing")?;
        ensure!(
            target
                .strip_prefix(l::TASK_PREFIX)
                .is_some_and(|name| !name.is_empty()),
            "process has no declared Task"
        );
        (
            Some(
                compiler
                    .index
                    .uuid_of(target)
                    .context("unbound business process Task")?
                    .to_owned(),
            ),
            0,
        )
    } else {
        ensure!(
            props.child_text("TaskNumberAutoPrefix") == Some(l::DONT_USE),
            "unmeasured task auto-prefix"
        );
        for name in ["Addressing", "MainAddressingAttribute"] {
            ensure!(
                props.child_text(name).is_some_and(str::is_empty),
                "unmeasured task addressing register or main attribute"
            );
        }
        (None, positive("DescriptionLength")?)
    };
    let mut generated_identities = BTreeSet::new();
    let mut slots = Vec::new();
    let source_slots = if kind == Kind::Process {
        l::PROCESS_SLOTS
    } else {
        l::TASK_SLOTS
    };
    ensure!(
        names.types.len() == source_slots.len() + 2 * facts.sections.len(),
        "process/task generated type count differs"
    );
    for (generated, (category, index)) in names.types.iter().zip(source_slots) {
        ensure!(
            &generated.category == category,
            "process/task generated type order differs"
        );
        for value in [&generated.type_id, &generated.value_id] {
            ensure!(
                ibcmd_1c_text::is_uuid_text(value),
                "invalid process/task generated UUID"
            );
            let id = Uuid::parse_str(value)?;
            ensure!(
                !id.is_nil()
                    && generated_identities.insert(id)
                    && TYPE_SET_ORDER
                        .iter()
                        .all(|reserved| !reserved.eq_ignore_ascii_case(value)),
                "aliased process/task generated type"
            );
        }
        slots.push(TypeSlot {
            type_id: generated.type_id.clone(),
            value_id: generated.value_id.clone(),
            index: *index,
        });
    }
    // The descriptor index lists the owner slots first, then a section
    // and row pair for each section. These pairs belong to the section.
    let members = if kind == Kind::Process && !facts.sections.is_empty() {
        let members = Members::parse(kind.kind(), tree)?;
        ensure!(
            members.attributes.is_empty()
                && members
                    .sections
                    .iter()
                    .map(|s| (&s.uuid, &s.name))
                    .eq(facts.sections.iter().map(|s| (&s.uuid, &s.name))),
            "process section membership differs from descriptor"
        );
        for (pair, (ty, value)) in names
            .types
            .iter()
            .skip(source_slots.len())
            .zip(facts.sections.iter().flat_map(|s| &s.types))
        {
            ensure!(
                &pair.type_id == ty && &pair.value_id == value,
                "process section types differ from descriptor"
            );
            for raw in [ty, value] {
                let id = super::wire_uuid(raw)?;
                let builtin = ibcmd_metadata_model::metadata_model::types::builtin_type_qname(
                    &id.to_string(),
                )
                .is_some();
                ensure!(
                    !builtin
                        && generated_identities.insert(id)
                        && TYPE_SET_ORDER.iter().all(|r| !r.eq_ignore_ascii_case(raw)),
                    "aliased or reserved process section type"
                );
            }
        }
        Some(members)
    } else {
        None
    };
    let mut addresses = Vec::new();
    let mut member_names = BTreeSet::new();
    if let Some(children) = object.child("ChildObjects") {
        for child in &children.children {
            if child.name == l::FORM_KIND {
                // The separately stored managed Form census was already
                // bound through the exact declaring parent/class before
                // this owner projection. It creates no application field.
                continue;
            }
            if child.name == TABULAR_SECTION_TAG && members.is_some() {
                // The bootstrap census checked every section and column
                // against the owner-qualified descriptor before decoding.
                continue;
            }
            ensure!(
                kind == Kind::Task && child.name == l::ADDRESS_KIND,
                "unmeasured business process/task child class"
            );
            let p = child
                .child("Properties")
                .context("task addressing properties")?;
            let mut member =
                Header::from_properties(child.attr("uuid").context("task addressing UUID")?, p);
            member.synonym = native_localized(member.synonym);
            validate_registry_identity(&member.name, &member.synonym)?;
            ensure!(
                member_names.insert(member.name.to_lowercase()),
                "duplicate task addressing name"
            );
            ensure!(
                names.children.contains(&(
                    format!(
                        "{}.{}.{}.{}",
                        kind.kind(),
                        header.name,
                        l::ADDRESS_KIND,
                        member.name
                    ),
                    member.uuid.clone()
                )),
                "task addressing member has no declared owner"
            );
            ensure!(
                p.child_text("Indexing") == Some(l::DONT_INDEX)
                    && p.child_text("AddressingDimension")
                        .is_some_and(str::is_empty),
                "unmeasured indexed or mapped task address"
            );
            let pattern = type_pattern(p.child("Type"), compiler)?;
            let [_, item] = pattern.as_list().context("task addressing type pattern")? else {
                anyhow::bail!("unmeasured task addressing type")
            };
            ensure!(
                item.as_list()
                    .and_then(|v| v.first())
                    .and_then(Brace::as_str)
                    == Some(l::STRING_PATTERN_TAG),
                "unmeasured task addressing type"
            );
            addresses.push(Address {
                header: member,
                pattern,
            });
        }
    }
    ensure!(
        addresses.len()
            + members
                .iter()
                .flat_map(|m| &m.sections)
                .map(|s| 1 + s.attributes.len())
                .sum::<usize>()
            == names.children.len(),
        "unrepresented process/task inline children"
    );
    let flowchart = staged
        .get(&format!("{}.{}", header.uuid, l::FLOWCHART_SUFFIX))
        .filter(|_| kind == Kind::Process)
        .map(|body| process_flowchart_route(&inflate_complete_row(body)?))
        .transpose()?;
    let presentations = l::PRESENTATIONS
        .iter()
        .map(|&prop| {
            (
                prop,
                native_localized(
                    props
                        .child(prop)
                        .map(|node| node.localized())
                        .unwrap_or_default(),
                ),
            )
        })
        .collect();
    Ok(Owner {
        header,
        facts,
        reserved_ids: if kind == Kind::Task {
            ibcmd_metadata_model::metadata_model::objects::task_reserved_uuids(tree)?
        } else {
            Vec::new()
        },
        kind,
        slots,
        number_length,
        variable,
        description_length,
        task,
        addresses,
        members,
        flowchart,
        include_help: flag("IncludeHelpInContents")?,
        standard_commands: flag("UseStandardCommands")?,
        presentations,
    })
}
pub(super) fn bind(owners: &[Owner], common: &CommonAttributes) -> Result<()> {
    for owner in owners {
        ensure!(
            common
                .applying(&owner.header.uuid)
                .iter()
                .all(|a| a.indexing == 0),
            "unmeasured indexed process/task common attribute"
        );
        if owner.kind == Kind::Process {
            let task = owners
                .iter()
                .find(|task| {
                    task.kind == Kind::Task && Some(&task.header.uuid) == owner.task.as_ref()
                })
                .context("process references an unrepresented Task")?;
            if let Some(route) = &owner.flowchart {
                let declared = task
                    .addresses
                    .iter()
                    .map(|a| Uuid::parse_str(&a.header.uuid))
                    .collect::<std::result::Result<BTreeSet<_>, _>>()?;
                ensure!(
                    route.addressing.is_subset(&declared),
                    "flowchart has an addressing attribute from another task"
                );
            }
        }
    }
    Ok(())
}
impl Owner {
    fn sections(&self) -> &[SectionMember] {
        self.members.as_ref().map_or(&[], |m| &m.sections)
    }
    pub(super) fn has_flowchart(&self) -> bool {
        self.kind == Kind::Process && self.flowchart.is_some()
    }
    pub(super) fn owns_route_point(&self, id: Uuid) -> bool {
        self.flowchart
            .as_ref()
            .is_some_and(|route| route.points.iter().any(|point| point.uuid == id))
    }
    fn inverse<'a>(&self, owners: &'a [Owner]) -> Vec<&'a Owner> {
        owners
            .iter()
            .filter(|item| item.task.as_ref() == Some(&self.header.uuid))
            .collect()
    }
    fn slot(&self, index: u32) -> Result<&str> {
        self.slots
            .iter()
            .find(|s| s.index == index)
            .map(|s| s.type_id.as_str())
            .context("process/task generated slot missing")
    }
    pub(super) fn records(
        &self,
        classes: &mut Vec<String>,
        configuration: &str,
    ) -> Result<Vec<NewRecord>> {
        let mut result = vec![NewRecord {
            uuid: self.header.uuid.clone(),
            parent: configuration.into(),
            kind: initial_class(classes, self.kind.class())?,
            name: self.header.name.clone(),
            synonyms: super::escaped_synonyms(self.header.synonym.clone()),
            flags: (
                u8::from(self.include_help),
                u8::from(self.standard_commands),
            ),
        }];
        for child in &self.addresses {
            result.push(NewRecord {
                uuid: child.header.uuid.clone(),
                parent: self.header.uuid.clone(),
                kind: initial_class(classes, l::ADDRESS_CLASS)?,
                name: child.header.name.clone(),
                synonyms: super::escaped_synonyms(child.header.synonym.clone()),
                flags: (0, 0),
            });
        }
        if !self.sections().is_empty() {
            crate::restructure::caches::registry::append_section_records(
                &mut result,
                &mut |class| initial_class(classes, class),
                self.kind.kind(),
                &self.header.uuid,
                self.sections(),
            )?;
        }
        Ok(result)
    }
    pub(super) fn allocation_count(&self) -> Option<usize> {
        1usize
            .checked_add(usize::from(self.kind == Kind::Process))?
            .checked_add(self.addresses.len())?
            .checked_add(super::physical::section_allocation_count(self.sections())?)
    }
    pub(super) fn allocate_main(&self, running: &mut Running) -> Result<()> {
        running.allocate(&self.header.uuid, self.kind.table())?;
        if self.kind == Kind::Process {
            running.allocate(&self.header.uuid, l::POINT_TABLE)?;
        }
        Ok(())
    }
    pub(super) fn allocate_members(
        &self,
        running: &mut Running,
        common: &CommonAttributes,
    ) -> Result<()> {
        for member in &self.addresses {
            running.allocate(&member.header.uuid, "Fld")?;
        }
        super::physical::allocate_shared_fields(&self.header.uuid, running, common)?;
        super::physical::allocate_sections(running, self.sections())
    }
    fn number(&self, names: &DbNames, kind: &str) -> Result<u64> {
        names
            .number_of(&self.header.uuid, kind)
            .context("process/task DBNames relation missing")
    }
    pub(super) fn append_names(&self, names: &DbNames, tables: &mut NamesTables) -> Result<()> {
        let number = self.number(names, self.kind.table())?;
        tables.entries.push(
            NewTable {
                kind: self.kind.kind(),
                name: &self.header.name,
                object: &self.header.uuid,
                table_number: number,
                ref_type_id: self.slot(l::REF_SLOT)?,
                predecessor: None,
                successor: None,
            }
            .entry()?,
        );
        if self.kind == Kind::Process {
            let number = self.number(names, l::POINT_TABLE)?;
            tables.entries.push(business_process_point_entry(
                &self.header.name,
                &self.header.uuid,
                number,
                self.slot(l::POINT_REF_SLOT)?,
            ));
        }
        Ok(())
    }
    pub(super) fn append_tables(
        &self,
        owners: &[Owner],
        names: &DbNames,
        context: &PhysicalContext,
        schema: &mut DbSchema,
        tables: &mut Vec<PhysicalTable>,
        seeds: &mut Vec<InitialTableRows>,
    ) -> Result<()> {
        let field = |id: &str, name: &str, pattern: &Brace| -> Result<FieldEntry> {
            let n = names
                .number_of(id, "Fld")
                .context("process/task field number missing")?;
            Ok(FieldEntry::new(
                &format!("Fld{n}"),
                false,
                pattern_types(pattern, &context.refs)
                    .with_context(|| format!("invalid process/task field {name}"))?,
            ))
        };
        let common = context
            .common
            .applying(&self.header.uuid)
            .into_iter()
            .map(|a| field(&a.uuid, &a.name, &a.pattern))
            .collect::<Result<Vec<_>>>()?;
        let candidates = if self.kind == Kind::Process {
            let main_number = self.number(names, l::PROCESS_TABLE)?;
            let [mut main, points] = business_process_entries(
                main_number,
                self.number(names, l::POINT_TABLE)?,
                self.number_length,
                singleton_task(owners)
                    .map(|task| task.number(names, l::TASK_TABLE))
                    .transpose()?,
                &common,
            )?;
            let owner = format!("{}{main_number}", l::PROCESS_TABLE);
            for section in self.sections() {
                let subtable = crate::restructure::entry::subtable_for_owner(
                    names,
                    &context.refs,
                    crate::restructure::entry::SectionOwner::BusinessProcess,
                    &owner,
                    section,
                )?;
                ibcmd_restructure::schema::push_subtable(&mut main, subtable)?;
            }
            vec![main, points]
        } else {
            let processes = self
                .inverse(owners)
                .iter()
                .map(|p| {
                    Ok((
                        p.number(names, l::PROCESS_TABLE)?,
                        p.number(names, l::POINT_TABLE)?,
                    ))
                })
                .collect::<Result<Vec<_>>>()?;
            let addressing = self
                .addresses
                .iter()
                .map(|a| {
                    let field = field(&a.header.uuid, &a.header.name, &a.pattern)?;
                    verify_index_key(&field, &a.header.name, "task addressing member")?;
                    Ok(field)
                })
                .collect::<Result<Vec<_>>>()?;
            vec![task_entry(TaskShape {
                number: self.number(names, l::TASK_TABLE)?,
                number_length: self.number_length,
                variable: self.variable,
                description_length: self.description_length,
                processes: &processes,
                addressing: &addressing,
                common: &common,
            })?]
        };
        let point_relation = if self.kind == Kind::Process {
            Some(format!(
                "_{}{}",
                l::POINT_TABLE,
                self.number(names, l::POINT_TABLE)?
            ))
        } else {
            None
        };
        let mut seeded = false;
        for entry in candidates {
            let physical = physical_tables(&TableView::new(&entry)?)?;
            if let Some(route) = &self.flowchart
                && let Some(table) = physical
                    .iter()
                    .find(|t| Some(&t.name) == point_relation.as_ref())
            {
                ensure!(!seeded, "multiple process point seed relations");
                let rows = route
                    .points
                    .iter()
                    .map(|point| {
                        vec![
                            InitialValue::reference(point.uuid.as_bytes()),
                            InitialValue::UnsignedDecimal(point.order),
                        ]
                    })
                    .collect();
                seeds.push(InitialTableRows::new(table, rows)?);
                seeded = true;
            }
            tables.extend(physical);
            schema.append_initial(entry)?;
        }
        ensure!(
            self.flowchart.is_none() || seeded,
            "process point seed relation missing"
        );
        Ok(())
    }
    fn reference_domain<'a>(
        property: &str,
        owners: impl Iterator<Item = &'a Owner>,
        slot: u32,
        names: &RefNames,
    ) -> Result<String> {
        let mut pattern = vec![Brace::str("Pattern")];
        for owner in owners {
            pattern.push(Brace::List(vec![
                Brace::str("#"),
                Brace::atom(owner.slot(slot)?),
            ]));
        }
        attribute_property(property, &Brace::List(pattern), false, names)
    }
    pub(super) fn xdto<'a>(
        &'a self,
        owners: &[Owner],
        names: &RefNames,
        common: &CommonAttributes,
    ) -> Result<InitialObject<'a>> {
        let family = if self.kind == Kind::Process {
            Family::BusinessProcess
        } else {
            Family::Task
        };
        let refkind = if self.kind == Kind::Process {
            "BusinessProcessRef"
        } else {
            "TaskRef"
        };
        let mut standard_lines = vec![
            reference_property("Ref", &format!("{refkind}.{}", self.header.name), false),
            primitive_property("DeletionMark", "xs:boolean", false),
            primitive_property("Date", "xs:dateTime", false),
            primitive_property("Number", "xs:string", false),
        ];
        let mut reserved = BTreeSet::from([
            "ref".to_owned(),
            "deletionmark".into(),
            "date".into(),
            "number".into(),
        ]);
        if self.kind == Kind::Process {
            standard_lines.extend([
                primitive_property("Completed", "xs:boolean", false),
                Self::reference_domain(
                    "HeadTask",
                    owners.iter().filter(|owner| owner.kind == Kind::Task),
                    l::REF_SLOT,
                    names,
                )?,
                primitive_property("Started", "xs:boolean", false),
            ]);
            reserved.extend(["completed".into(), "headtask".into(), "started".into()]);
        } else {
            standard_lines.push(primitive_property("Description", "xs:string", false));
            reserved.insert("description".into());
            reserved.insert("executed".into());
            let inverse = self.inverse(owners);
            if !inverse.is_empty() {
                standard_lines.extend([
                    Self::reference_domain(
                        "BusinessProcess",
                        inverse.iter().copied(),
                        l::REF_SLOT,
                        names,
                    )?,
                    Self::reference_domain(
                        "RoutePoint",
                        inverse.iter().copied(),
                        l::POINT_REF_SLOT,
                        names,
                    )?,
                ]);
                reserved.extend(["businessprocess".into(), "routepoint".into()]);
            }
            standard_lines.push(primitive_property("Executed", "xs:boolean", false));
        }
        let mut attribute_lines = Vec::new();
        for (name, pattern) in self
            .addresses
            .iter()
            .map(|a| (&a.header.name, &a.pattern))
            .chain(
                common
                    .applying(&self.header.uuid)
                    .into_iter()
                    .map(|a| (&a.name, &a.pattern)),
            )
        {
            ensure!(
                reserved.insert(name.to_lowercase()),
                "duplicate business process/task XDTO property"
            );
            attribute_lines.push(attribute_property(name, pattern, false, names)?);
        }
        for section in self.sections() {
            ensure!(
                reserved.insert(section.name.to_lowercase()),
                "duplicate process section property"
            );
        }
        let section_blocks = super::physical::append_section_xdto(
            family,
            &self.header.name,
            self.sections(),
            names,
            &mut attribute_lines,
        )?;
        Ok(InitialObject {
            family,
            name: &self.header.name,
            standard_lines,
            attribute_lines,
            section_blocks,
        })
    }
}

pub(super) fn append_caches(
    owners: &[Owner],
    collections: &[Collection],
    sections: &mut Vec<Section>,
    sets: &mut TypeSets,
    synonyms: &mut Synonyms,
    help: &mut Vec<HelpEntry>,
) -> Result<()> {
    for kind in [Kind::Process, Kind::Task] {
        let items = owners
            .iter()
            .filter(|owner| owner.kind == kind)
            .collect::<Vec<_>>();
        if items.is_empty() {
            continue;
        }
        let order = iteration_order(items.iter().map(|owner| owner.header.uuid.as_str()))?;
        sections.push(Section {
            class: kind.class().into(),
            entries: order
                .into_iter()
                .map(|id| Entry {
                    object: id.into(),
                    types: items
                        .iter()
                        .find(|o| o.header.uuid == id)
                        .expect("input process/task owner")
                        .slots
                        .clone(),
                })
                .collect(),
        });
        super::physical::append_section_types(
            kind.kind(),
            items.iter().map(|o| &o.facts),
            sections,
        )?;
        for owner in items {
            sets.add_object(
                kind.kind(),
                &owner
                    .slots
                    .iter()
                    .map(|s| (s.index, s.type_id.clone()))
                    .collect::<Vec<_>>(),
            )?;
            for (prop, pairs) in &owner.presentations {
                if !pairs.is_empty() {
                    synonyms.add_initial_object(
                        prop,
                        &owner.header.uuid,
                        pairs,
                        collections,
                        &kind_of_class,
                    )?;
                }
            }
            let mut props = Vec::new();
            let inverse = owner.inverse(owners);
            if kind == Kind::Task && !inverse.is_empty() {
                let pattern = Brace::List(
                    [Brace::num(0), Brace::atom(inverse.len())]
                        .into_iter()
                        .chain(inverse.iter().map(|process| {
                            Brace::List(vec![
                                Brace::str("#"),
                                Brace::atom(METADATA_OBJECT_REF_TYPE),
                                Brace::List(vec![Brace::num(1), Brace::atom(&process.header.uuid)]),
                            ])
                        }))
                        .collect(),
                );
                props.push((
                    l::PROCESS_LINK_PROPERTY.into(),
                    Brace::List(vec![
                        Brace::str("#"),
                        Brace::atom(TYPE_PATTERN_CLASS),
                        pattern,
                    ]),
                ));
            }
            props.push(initial_ref_type_property(owner.slot(l::REF_SLOT)?));
            help.push(HelpEntry {
                key: owner.header.uuid.clone(),
                props,
            });
        }
    }
    Ok(())
}

pub(super) fn validate_reserved(
    owners: &[Owner],
    identities: &BTreeSet<Uuid>,
    classes: &[String],
    context: &ibcmd_metadata_model::metadata_model::export::ExportContext,
) -> Result<()> {
    use ibcmd_restructure::service_cache as protocol;
    for id in owners.iter().flat_map(|owner| owner.reserved_ids.iter()) {
        let raw = id.hyphenated().to_string();
        let builtin = ibcmd_metadata_model::metadata_model::types::builtin_type_qname(&raw);
        ensure!(
            !identities.contains(id)
                && context.names.name(&raw).is_none()
                && context.names.type_name(&raw).is_none()
                && !owners.iter().any(|owner| owner.owns_route_point(*id))
                && !classes.contains(&raw)
                && kind_of_class(&raw).is_none()
                && !protocol::TYPE_SET_ORDER.contains(&raw.as_str())
                && !protocol::GLOBAL_PROPERTY_IDS.contains(&raw.as_str())
                && raw != protocol::TYPE_PATTERN_CLASS
                && builtin.is_none(),
            "Task reserved UUID aliases a registered metadata or service identity"
        );
    }
    Ok(())
}
