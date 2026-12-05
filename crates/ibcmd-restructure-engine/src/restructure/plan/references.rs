//! Direct reference additions to existing physical objects. The stored
//! NamesTables, both descriptor images, DBNames and DBSchema must agree.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    export::{names::owned_objects_strict, object_names, owned_object_names},
    root::export::{ConfigurationServiceFacts, configuration_service_facts},
};
use ibcmd_restructure::configuration_service::{inflate_complete_row, parse_root_plain};
use uuid::Uuid;

use super::{
    COMPOSITE_DISCRIMINATOR_TAG, Inputs, NUMBER_TAG, PATTERN_REFERENCE_TAG, PATTERN_TAG,
    REFERENCE_TAG, STRING_TAG,
};
use crate::metadata_model::brace::{Brace, parse_row_strict};
use crate::restructure::object::{RetainedInformationRegister, WorkflowShape};
use crate::restructure::{
    caches::{
        facts::ObjectFacts,
        names_tables::{
            Entry, NamesTables, NewTable, TableRef, business_process_point_entry, kind_names,
        },
        plan::rows,
        xdto_types::{RefNames, attribute_property},
    },
    catalog::{AttributeFacts, type_entries},
    entry::{RefTables, attribute_pattern_types},
    names::DbNames,
    schema::{DbSchema, SqlType, TypeEntry, physical_tables},
    xdto,
};
use ibcmd_restructure::schema::{
    account_chart_layout, business_task_layout as process_layout, calculation_layout,
    characteristic_chart_layout, document_journal_layout,
    information_register_layout as information,
};

fn wire_id(text: &str) -> Result<Uuid> {
    ensure!(
        crate::text::is_uuid_text(text),
        "invalid reference UUID spelling"
    );
    let id = Uuid::parse_str(text)?;
    ensure!(!id.is_nil(), "nil reference identity");
    Ok(id)
}

fn unique<T>(mut items: impl Iterator<Item = T>, message: &str) -> Result<T> {
    let result = items.next().context(message.to_owned())?;
    ensure!(items.next().is_none(), "duplicate {message}");
    Ok(result)
}

fn matches_entry(actual: &Entry, expected: &Entry) -> Result<bool> {
    // UUID spelling is not a second identity. Keep names, flags and table
    // allocation exact while comparing the two UUIDs semantically.
    let mut normalized = actual.clone();
    normalized.object = wire_id(&normalized.object)?.to_string();
    if let Some(table) = &mut normalized.table {
        table.type_id = wire_id(&table.type_id)?.to_string();
    }
    Ok(&normalized == expected)
}

fn declared_pair(
    image: &DescriptorGraph<'_>,
    facts: &ObjectFacts,
    owner: Uuid,
    id: Uuid,
    category: &str,
) -> Result<GeneratedPair> {
    let generated = unique(
        facts.generated.iter().filter(|generated| {
            Uuid::parse_str(&generated.type_id).ok() == Some(id)
                || Uuid::parse_str(&generated.value_id).ok() == Some(id)
        }),
        "reference descriptor generated type binding",
    )?;
    ensure!(
        generated.category == category
            && wire_id(&generated.type_id)? == id
            && wire_id(&generated.value_id)? != id,
        "reference descriptor does not declare the bound {category} type"
    );
    let pair = GeneratedPair {
        owner,
        type_id: id,
        value_id: wire_id(&generated.value_id)?,
        category: category.to_owned(),
    };
    image.bind(&pair)?;
    Ok(pair)
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct GeneratedPair {
    owner: Uuid,
    type_id: Uuid,
    value_id: Uuid,
    category: String,
}

/// The target's type and value identities must be unique in the complete
/// active/staged metadata graph, not merely in the table cache. A non-table
/// generated type or embedded child may have no NamesTables entry at all.
struct DescriptorGraph<'a> {
    descriptors: BTreeMap<Uuid, &'a Vec<u8>>,
    root: ConfigurationServiceFacts,
    metadata: BTreeSet<Uuid>,
    inline_owners: BTreeMap<Uuid, Option<Uuid>>,
    // None means an identity has more than one occurrence, even within one
    // owner. Never choose an arbitrary occurrence from an ambiguous graph.
    generated: BTreeMap<Uuid, Option<GeneratedPair>>,
}

impl<'a> DescriptorGraph<'a> {
    fn indexed_rows(rows: &'a BTreeMap<String, Vec<u8>>) -> Result<BTreeMap<Uuid, &'a Vec<u8>>> {
        let mut descriptors = BTreeMap::new();
        for (name, bytes) in rows {
            if let Ok(identity) = Uuid::parse_str(name) {
                ensure!(
                    wire_id(name)? == identity && descriptors.insert(identity, bytes).is_none(),
                    "ambiguous reference descriptor identity"
                );
            }
        }
        Ok(descriptors)
    }

    fn read(rows: &'a BTreeMap<String, Vec<u8>>, id: Uuid) -> Result<Self> {
        Self::read_indexed(Self::indexed_rows(rows)?, id)
    }

    fn read_indexed(descriptors: BTreeMap<Uuid, &'a Vec<u8>>, id: Uuid) -> Result<Self> {
        let descriptor = |owner: Uuid| -> Result<Brace> {
            parse_row_strict(&inflate_complete_row(
                descriptors
                    .get(&owner)
                    .context("reference descriptor binding")?,
            )?)
        };
        let root = configuration_service_facts(&descriptor(id)?)?;
        ensure!(
            wire_id(&root.uuid)? == id,
            "reference configuration identity differs"
        );
        let mut metadata = descriptors.keys().copied().collect::<BTreeSet<_>>();
        metadata.insert(wire_id(&root.module_group_uuid)?);
        let mut generated = BTreeMap::new();
        let mut inline_owners = BTreeMap::new();
        let mut pending = Vec::new();
        for (kind, objects) in &root.children {
            for object in objects {
                pending.try_reserve(1)?;
                pending.push((wire_id(object)?, kind.as_str(), None::<String>));
            }
        }
        let mut processed = BTreeSet::from([id]);
        while let Some((owner, kind, parent)) = pending.pop() {
            ensure!(
                processed.insert(owner),
                "reference descriptor graph has duplicate ownership"
            );
            let tree = descriptor(owner)?;
            let names = if let Some(parent) = parent.as_deref() {
                owned_object_names(kind, &tree, parent)?
            } else {
                object_names(kind, &tree)?
            };
            ensure!(
                wire_id(&names.uuid)? == owner,
                "reference descriptor identity differs from root graph"
            );
            for (_, child) in names.children {
                let child = wire_id(&child)?;
                metadata.insert(child);
                inline_owners
                    .entry(child)
                    .and_modify(|previous| *previous = None)
                    .or_insert(Some(owner));
            }
            for name in names.types {
                let pair = GeneratedPair {
                    owner,
                    type_id: wire_id(&name.type_id)?,
                    value_id: wire_id(&name.value_id)?,
                    category: name.category,
                };
                for identity in [pair.type_id, pair.value_id] {
                    generated
                        .entry(identity)
                        .and_modify(|previous| *previous = None)
                        .or_insert_with(|| Some(pair.clone()));
                }
            }
            // External data source tables/cubes, recalculations, and other
            // separately stored owned descriptors use the model's own routes.
            // No depth ceiling or field-position guesses are needed.
            let children = owned_objects_strict(&tree)?;
            pending.try_reserve(children.len())?;
            for (kind, child) in children {
                pending.push((wire_id(&child)?, kind, Some(names.full_name.clone())));
            }
        }
        ensure!(
            descriptors.keys().all(|key| processed.contains(key)),
            "reference descriptor graph has unclassified rows"
        );
        Ok(Self {
            descriptors,
            root,
            metadata,
            inline_owners,
            generated,
        })
    }

    fn descriptor(&self, owner: Uuid) -> Result<Brace> {
        parse_row_strict(&inflate_complete_row(
            self.descriptors
                .get(&owner)
                .context("reference descriptor binding")?,
        )?)
    }

    fn bind(&self, pair: &GeneratedPair) -> Result<()> {
        for identity in [pair.type_id, pair.value_id] {
            ensure!(
                !self.metadata.contains(&identity)
                    && self.generated.get(&identity).and_then(Option::as_ref) == Some(pair),
                "ambiguous reference generated identity {identity}"
            );
        }
        Ok(())
    }
}

/// ConfigSave is a sparse overlay, not necessarily a second complete Config.
/// A descriptor explicitly named in the stage must have its own bytes; an
/// absent name denotes retention. The enclosing planner has already checked
/// the deletion list, so no removed object can be silently reinstated here.
fn effective_descriptor_rows<'a>(
    active: &BTreeMap<Uuid, &'a Vec<u8>>,
    stage_files: &BTreeSet<String>,
    staged: &'a BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<Uuid, &'a Vec<u8>>> {
    let staged = DescriptorGraph::indexed_rows(staged)?;
    let mut named = BTreeSet::new();
    for name in stage_files {
        if Uuid::parse_str(name).is_ok() {
            ensure!(
                named.insert(wire_id(name)?),
                "ambiguous staged descriptor file identity"
            );
        }
    }
    ensure!(
        staged.keys().copied().collect::<BTreeSet<_>>() == named,
        "staged reference descriptor file census differs"
    );
    let mut effective = active.clone();
    effective.extend(staged);
    Ok(effective)
}

struct ContextualNames<'a> {
    tables: NamesTables,
    active: DescriptorGraph<'a>,
    staged: DescriptorGraph<'a>,
}

impl<'a> ContextualNames<'a> {
    fn read(inputs: &'a Inputs) -> Result<Self> {
        let configuration = parse_root_plain(&inflate_complete_row(&inputs.root_row)?)?;
        let id = wire_id(&configuration.configuration_uuid)?;
        let (_, bytes) = unique(
            inputs
                .cache_rows
                .iter()
                .filter(|(name, _)| name.eq_ignore_ascii_case(rows::NAMES_TABLES)),
            "reference NamesTables cache row",
        )?;
        let text = inflate_complete_row(bytes)?;
        parse_row_strict(&text)?;
        let active = DescriptorGraph::read(&inputs.staged.old_descriptors, id)?;
        let effective = effective_descriptor_rows(
            &active.descriptors,
            &inputs.staged.new_files,
            &inputs.staged.new_descriptors,
        )?;
        let staged = DescriptorGraph::read_indexed(effective, id)?;
        Ok(Self {
            tables: NamesTables::parse(&text)?,
            active,
            staged,
        })
    }
}

/// Lazily checked only for explicit, single direct-reference additions. The
/// existing primitive API and its diagnostics remain unchanged for all other
/// inputs. Reuse a validated binding for every attribute with that type.
pub(super) struct References<'a> {
    inputs: &'a Inputs,
    schema: &'a DbSchema,
    names: &'a DbNames,
    context: RefCell<Option<ContextualNames<'a>>>,
    bindings: RefCell<BTreeMap<Uuid, Entry>>,
}

/// Exact retained application allocations for the reference-owner subset.
/// Every direct field is bound to the actual owning main table; subordinate
/// or unrelated allocations must be accounted for by a further typed proof.
pub(super) struct ReferenceLedger {
    pub tables: BTreeMap<u64, String>,
    pub fields: BTreeMap<u64, u64>,
    pub post_constants_reservations: u64,
    /// Every identity in either complete metadata graph, including generated
    /// value/type identities. An absent physical field alone does not prove
    /// that its historical name is eligible for eviction.
    pub active_or_staged_identities: BTreeSet<Uuid>,
    pub has_information_register: bool,
}

impl<'a> References<'a> {
    /// Registers have no Ref identity column. Bind their own value table to
    /// NamesTables' nil-type record and the complete declaration graph, never
    /// reinterpret an arbitrary generated Record type as a reference.
    pub(super) fn require_information_register(
        &self,
        register: &RetainedInformationRegister,
    ) -> Result<()> {
        let mut context = self.context.borrow_mut();
        if context.is_none() {
            *context = Some(ContextualNames::read(self.inputs)?);
        }
        let context = context.as_ref().expect("initialized above");
        let owner = wire_id(&register.uuid)?;
        let number = RetainedInformationRegister::allocation(
            self.names,
            &register.uuid,
            information::TABLE_KIND,
        )?;
        let sql = format!("{}{number}", information::TABLE_KIND);
        let entry = unique(
            context
                .tables
                .entries
                .iter()
                .filter(|entry| Uuid::parse_str(&entry.object).ok() == Some(owner)),
            "register NamesTables owner binding",
        )?;
        let expected = Entry {
            name: format!("{}.{}", information::KIND, register.name),
            russian_name: format!("{}.{}", information::RUSSIAN_KIND, register.name),
            object: register.uuid.clone(),
            a: 1,
            b: 0,
            table: Some(TableRef {
                sql: sql.clone(),
                number,
                type_id: ibcmd_restructure::brace::NIL_UUID.into(),
            }),
        };
        ensure!(
            entry == &expected,
            "register NamesTables allocation differs"
        );
        unique(
            context.tables.entries.iter().filter(|entry| {
                entry.table.as_ref().is_some_and(|table| {
                    table.sql.eq_ignore_ascii_case(&sql) || table.number == number
                })
            }),
            "register physical NamesTables binding",
        )?;
        let mut before_pairs = None;
        for image in [&context.active, &context.staged] {
            let group = unique(
                image.root.children.iter().flat_map(|(kind, objects)| {
                    objects.iter().filter_map(move |object| {
                        (Uuid::parse_str(object).ok() == Some(owner)).then_some(kind)
                    })
                }),
                "register root collection binding",
            )?;
            ensure!(
                group == information::KIND,
                "register owner is declared outside InformationRegister"
            );
            ensure!(
                !image
                    .root
                    .children
                    .iter()
                    .any(|(kind, objects)| kind == information::COMMON_ATTRIBUTE_KIND
                        && !objects.is_empty()),
                "retained register common-attribute scope requires its own proof"
            );
            let tree = image.descriptor(owner)?;
            let facts = RetainedInformationRegister::parse(&tree)?;
            ensure!(
                facts.uuid == register.uuid && facts.name == register.name,
                "register descriptor identity differs"
            );
            for (_, member) in facts.members() {
                let member = wire_id(&member.uuid)?;
                ensure!(
                    image.inline_owners.get(&member) == Some(&Some(owner))
                        && !image.descriptors.contains_key(&member)
                        && !image.generated.contains_key(&member),
                    "register member has ambiguous metadata ownership"
                );
            }
            let names = object_names(information::KIND, &tree)?;
            ensure!(
                names.types.len() == information::SOURCE_TYPE_SLOTS.len(),
                "register generated type census differs"
            );
            let mut pairs = Vec::new();
            for (generated, (category, _)) in names.types.iter().zip(information::SOURCE_TYPE_SLOTS)
            {
                ensure!(
                    generated.category == *category,
                    "register generated type order differs"
                );
                let pair = GeneratedPair {
                    owner,
                    type_id: wire_id(&generated.type_id)?,
                    value_id: wire_id(&generated.value_id)?,
                    category: generated.category.clone(),
                };
                ensure!(
                    pair.type_id != pair.value_id,
                    "register generated identity is aliased"
                );
                image.bind(&pair)?;
                pairs.push(pair);
            }
            if let Some(before) = &before_pairs {
                ensure!(before == &pairs, "register generated identities changed");
            } else {
                before_pairs = Some(pairs);
            }
            for (_, docs) in image
                .root
                .children
                .iter()
                .filter(|(kind, _)| kind == ibcmd_restructure::service_cache::DOCUMENT_KIND)
            {
                for document in docs {
                    let facts = ObjectFacts::parse(
                        ibcmd_restructure::service_cache::DOCUMENT_KIND,
                        &image.descriptor(wire_id(document)?)?,
                    )?;
                    ensure!(
                        !facts
                            .references("RegisterRecords")?
                            .iter()
                            .any(|id| id.eq_ignore_ascii_case(&register.uuid)),
                        "independent retained register has an unexpected recorder"
                    );
                }
            }
        }
        let position = self
            .schema
            .position(&sql)
            .context("register table is missing from DBSchema")?;
        // The binding guard above establishes the complete declaration
        // domain. The old relation is reconstructed in the planner using
        // references.types, including direct references.
        ensure!(
            self.schema.view(position)?.number()? == number,
            "register DBSchema allocation differs"
        );
        Ok(())
    }

    pub(super) fn information_register_xdto_property(
        &self,
        member: &AttributeFacts,
        key: bool,
    ) -> Result<String> {
        self.types(member)?;
        let mut context = self.context.borrow_mut();
        if context.is_none() {
            *context = Some(ContextualNames::read(self.inputs)?);
        }
        let context = context.as_ref().expect("initialized above");
        let refs = RefNames::build(&context.tables);
        crate::restructure::bootstrap::information_registers::register_property(
            &member.name,
            &member.pattern_node,
            key,
            &refs,
        )
    }

    pub(super) fn require_owner(
        &self,
        owner: &str,
        reference: &str,
        number: u64,
        kind: &str,
    ) -> Result<()> {
        let entry = self.binding_id(wire_id(reference)?)?;
        let table = entry
            .table
            .context("retained owner has no reference table")?;
        ensure!(
            wire_id(&entry.object)? == wire_id(owner)?
                && table.number == number
                && table.sql == format!("{kind}{number}"),
            "retained owner reference allocation differs"
        );
        Ok(())
    }
    pub(super) fn new(inputs: &'a Inputs, schema: &'a DbSchema, names: &'a DbNames) -> Self {
        Self {
            inputs,
            schema,
            names,
            context: RefCell::new(None),
            bindings: RefCell::new(BTreeMap::new()),
        }
    }

    /// Bind the complete task domain and process-to-task inverse graph, not
    /// merely the one Task property on the changed process. A HeadTask is
    /// monomorphic only when the whole configuration has exactly one Task.
    pub(super) fn workflow_shape(&self, owner: &str) -> Result<WorkflowShape> {
        type TaskDomain = BTreeMap<Uuid, Uuid>;
        type ProcessDomain = BTreeMap<Uuid, (Uuid, Uuid)>;
        fn graph(image: &DescriptorGraph<'_>) -> Result<(TaskDomain, ProcessDomain)> {
            let mut tasks = BTreeMap::new();
            let mut processes = BTreeMap::new();
            for kind in [process_layout::TASK, process_layout::BUSINESS_PROCESS] {
                if let Some((_, objects)) = image
                    .root
                    .children
                    .iter()
                    .find(|(family, _)| family == kind)
                {
                    for id in objects {
                        let id = wire_id(id)?;
                        let facts = ObjectFacts::parse(kind, &image.descriptor(id)?)?;
                        let reference = wire_id(&facts.generated_type("Ref")?.type_id)?;
                        ensure!(
                            wire_id(&facts.uuid)? == id,
                            "workflow descriptor identity differs"
                        );
                        if kind == process_layout::TASK {
                            ensure!(
                                tasks.insert(id, reference).is_none(),
                                "duplicate workflow task"
                            );
                        } else {
                            let target = wire_id(
                                facts
                                    .slot("Task")?
                                    .as_atom()
                                    .context("process Task must be a metadata UUID")?,
                            )?;
                            ensure!(
                                tasks.contains_key(&target),
                                "retained process has an unbound Task"
                            );
                            ensure!(
                                processes.insert(id, (reference, target)).is_none(),
                                "duplicate workflow process"
                            );
                        }
                    }
                }
            }
            Ok((tasks, processes))
        }
        let (tasks, processes) = {
            let mut context = self.context.borrow_mut();
            if context.is_none() {
                *context = Some(ContextualNames::read(self.inputs)?);
            }
            let context = context.as_ref().expect("initialized above");
            let active = graph(&context.active)?;
            ensure!(
                active == graph(&context.staged)?,
                "retained workflow reference domain or inverse graph changed"
            );
            active
        };
        let owner = wire_id(owner)?;
        let mut result = WorkflowShape::default();
        let mut task_numbers = Vec::new();
        for (task, reference) in tasks {
            let binding = self.binding_id(reference)?;
            ensure!(
                wire_id(&binding.object)? == task,
                "retained workflow task table owner differs"
            );
            task_numbers.push(binding.table.context("retained task has no table")?.number);
        }
        if let [number] = task_numbers.as_slice() {
            result.singleton_task = Some(*number);
        }
        for (process, (reference, target)) in processes {
            let binding = self.binding_id(reference)?;
            ensure!(
                wire_id(&binding.object)? == process,
                "retained workflow process table owner differs"
            );
            let number = binding
                .table
                .context("retained process has no table")?
                .number;
            let points = self
                .names
                .number_of(&binding.object, process_layout::POINT_TABLE)
                .context("retained process has no route-point allocation")?;
            if target == owner {
                let expected = ibcmd_restructure::schema::business_process_point_entry(points)?;
                let view = ibcmd_restructure::schema::TableView::new(&expected)?;
                let position = self
                    .schema
                    .position(view.name())
                    .context("inverse route-point relation is absent")?;
                ensure!(
                    self.schema.tables()[position] == expected,
                    "inverse route-point schema differs from the initial typed projection"
                );
                result.read_only_relations.extend(physical_tables(&view)?);
                result.processes.push((number, points));
            }
        }
        Ok(result)
    }

    fn allocation(
        &self,
        entries: &[Entry],
        entry: &Entry,
        table_kind: &str,
        owner: Uuid,
    ) -> Result<()> {
        let table = entry
            .table
            .as_ref()
            .context("reference allocation has no table")?;
        ensure!(table.number > 0, "reference table number is zero");
        let identity = wire_id(&table.type_id)?;
        unique(
            entries.iter().filter(|candidate| {
                candidate
                    .table
                    .as_ref()
                    .is_some_and(|other| Uuid::parse_str(&other.type_id).ok() == Some(identity))
            }),
            "reference type NamesTables binding",
        )?;
        unique(
            entries.iter().filter(|candidate| {
                candidate
                    .table
                    .as_ref()
                    .is_some_and(|other| other.sql.eq_ignore_ascii_case(&table.sql))
            }),
            "reference physical NamesTables binding",
        )?;
        let names = unique(
            self.names
                .entries_of(&entry.object)
                .filter(|record| record.kind == table_kind),
            "reference DBNames object binding",
        )?;
        let numbered = unique(
            self.names
                .entries
                .iter()
                .filter(|record| record.kind == table_kind && record.number == table.number),
            "reference DBNames table binding",
        )?;
        ensure!(
            names.number == table.number && wire_id(&numbered.uuid)? == owner,
            "reference DBNames binding differs"
        );
        let mut views = Vec::new();
        for position in 0..self.schema.len() {
            let view = self.schema.view(position)?;
            if view.name().eq_ignore_ascii_case(&table.sql) {
                views.push(view);
            }
        }
        let view = unique(views.into_iter(), "reference DBSchema table binding")?;
        ensure!(
            view.name() == table.sql
                && view.number()? == table.number
                && view.is_object_table()
                && view.owner_name().is_empty(),
            "reference DBSchema relation identity differs"
        );
        let tables = physical_tables(&view)?;
        let main = tables.first().context("missing reference physical table")?;
        let key = unique(
            main.columns
                .iter()
                .filter(|column| column.name.eq_ignore_ascii_case("_IDRRef")),
            "reference physical identity column",
        )?;
        ensure!(
            main.name == format!("_{}", table.sql)
                && key.sql_type == SqlType::Reference
                && !key.nullable
                && !key.identity,
            "reference physical identity differs from native reference storage"
        );
        Ok(())
    }

    fn binding(&self, pattern: &Brace) -> Result<Entry> {
        let Some([head, item]) = pattern.as_list() else {
            anyhow::bail!("not a single direct reference pattern");
        };
        let Some([tag, id]) = item.as_list() else {
            anyhow::bail!("not a direct reference item");
        };
        ensure!(
            head.as_str() == Some("Pattern") && tag.as_str() == Some("#"),
            "not a direct reference pattern"
        );
        let id = wire_id(id.as_atom().context("reference type is not a plain UUID")?)?;
        self.binding_id(id)
    }

    /// The single non-indexed Number/String/direct-reference composite
    /// measured for MSSQL S1-G. Resolve its one reference with the same
    /// complete active + staged descriptor proof as a direct field.
    fn mssql_s1g_binding(&self, pattern: &Brace) -> Result<Entry> {
        let items = pattern.as_list().context("S1-G composite has no pattern")?;
        ensure!(
            items.len() == 4 && items.first().and_then(Brace::as_str) == Some(PATTERN_TAG),
            "S1-G composite must contain exactly Number, String and one direct reference"
        );
        let mut tags = BTreeSet::new();
        let mut reference = None;
        for item in &items[1..] {
            let fields = item
                .as_list()
                .context("S1-G composite item is not a list")?;
            let tag = fields
                .first()
                .and_then(Brace::as_str)
                .context("S1-G composite item has no tag")?;
            let supported = matches!(tag, NUMBER_TAG | STRING_TAG | PATTERN_REFERENCE_TAG);
            ensure!(
                supported && tags.insert(tag),
                "S1-G composite has unsupported or duplicate item"
            );
            if tag == PATTERN_REFERENCE_TAG {
                let [_, identity] = fields else {
                    anyhow::bail!("S1-G reference item has unexpected fields");
                };
                reference = Some(wire_id(
                    identity
                        .as_atom()
                        .context("S1-G reference type is not a UUID")?,
                )?);
            }
        }
        self.binding_id(reference.context("S1-G composite reference is absent")?)
    }

    pub(super) fn mssql_s1g_types(&self, attribute: &AttributeFacts) -> Result<Vec<TypeEntry>> {
        let entry = self.mssql_s1g_binding(&attribute.pattern_node)?;
        let table = entry
            .table
            .context("validated composite reference has no table")?;
        let refs = RefTables::default().with_table(&entry.object, &table.type_id, &table.sql);
        let types = attribute_pattern_types(&attribute.name, &attribute.pattern_node, &refs)?;
        ensure!(
            types.iter().map(|part| part.tag.as_str()).eq([
                COMPOSITE_DISCRIMINATOR_TAG,
                NUMBER_TAG,
                STRING_TAG,
                REFERENCE_TAG
            ]) && types.last().is_some_and(|part| !part.reference.is_empty()),
            "S1-G composite lowering differs from the measured typed field"
        );
        Ok(types)
    }

    fn binding_id(&self, id: Uuid) -> Result<Entry> {
        if let Some(entry) = self.bindings.borrow().get(&id) {
            return Ok(entry.clone());
        }
        let mut context = self.context.borrow_mut();
        if context.is_none() {
            *context = Some(ContextualNames::read(self.inputs)?);
        }
        let context = context.as_ref().expect("initialized above");
        let entries = &context.tables.entries;
        let entry = unique(
            entries.iter().filter(|entry| {
                entry
                    .table
                    .as_ref()
                    .is_some_and(|table| Uuid::parse_str(&table.type_id).ok() == Some(id))
            }),
            "reference type NamesTables binding",
        )?;
        let table = entry
            .table
            .as_ref()
            .context("reference NamesTables entry lacks a table")?;
        ensure!(
            wire_id(&table.type_id)? == id,
            "reference cache type differs"
        );
        let owner = wire_id(&entry.object)?;
        let (kind, name) = entry
            .name
            .split_once('.')
            .context("reference has no metadata kind and name")?;
        let (_, table_kind) = kind_names(kind).context("missing reference table kind")?;
        let expected = NewTable {
            kind,
            name,
            object: &entry.object,
            table_number: table.number,
            ref_type_id: &table.type_id,
            predecessor: None,
            successor: None,
        }
        .entry()?;
        let ref_name = format!("{kind}Ref.{name}");
        let xdto = RefNames::build(&NamesTables {
            entries: vec![entry.clone()],
            rest: Vec::new(),
        });
        ensure!(
            matches_entry(entry, &expected)? && xdto.get(&table.type_id) == Some(ref_name.as_str()),
            "reference NamesTables identity is inconsistent"
        );
        let mut companions = entries.iter().filter(|candidate| {
            Uuid::parse_str(&candidate.object).ok() == Some(owner)
                && !std::ptr::eq(*candidate, entry)
        });
        let point = if kind == process_layout::BUSINESS_PROCESS {
            let secondary = unique(
                companions,
                "BusinessProcess route-point NamesTables binding",
            )?;
            let points = secondary
                .table
                .as_ref()
                .context("route-point NamesTables entry lacks a table")?;
            ensure!(
                matches_entry(
                    secondary,
                    &business_process_point_entry(
                        name,
                        &entry.object,
                        points.number,
                        &points.type_id
                    )
                )?,
                "BusinessProcess route-point NamesTables identity differs"
            );
            self.allocation(entries, secondary, process_layout::POINT_TABLE, owner)?;
            Some(wire_id(&points.type_id)?)
        } else {
            ensure!(
                companions.next().is_none(),
                "duplicate reference object NamesTables binding"
            );
            None
        };
        let mut bound_pair = None;
        for image in [&context.active, &context.staged] {
            let group = unique(
                image.root.children.iter().flat_map(|(group, objects)| {
                    objects.iter().filter_map(move |object| {
                        (Uuid::parse_str(object).ok() == Some(owner)).then_some(group)
                    })
                }),
                "reference root collection binding",
            )?;
            ensure!(
                group == kind,
                "reference target belongs to another metadata kind"
            );
            let facts = ObjectFacts::parse(kind, &image.descriptor(owner)?)?;
            ensure!(
                wire_id(&facts.uuid)? == owner && facts.name == name,
                "reference descriptor identity differs"
            );
            let pair = (
                declared_pair(image, &facts, owner, id, "Ref")?,
                point
                    .map(|id| {
                        declared_pair(image, &facts, owner, id, process_layout::POINT_REF_CATEGORY)
                    })
                    .transpose()?,
            );
            if let Some(active) = &bound_pair {
                ensure!(
                    active == &pair,
                    "active and staged reference type/value identities differ"
                );
            } else {
                bound_pair = Some(pair);
            }
        }
        self.allocation(entries, entry, table_kind, owner)?;
        self.bindings.borrow_mut().insert(id, entry.clone());
        Ok(entry.clone())
    }

    /// Prove the complete retained primary-reference ledger, rather than
    /// inferring vacant global numbers from an absent DBNames entry alone.
    pub(super) fn reference_ledger(&self, register_scope: bool) -> Result<ReferenceLedger> {
        let (declarations, registers, post_constants_reservations, active_or_staged_identities) = {
            let mut context = self.context.borrow_mut();
            if context.is_none() {
                *context = Some(ContextualNames::read(self.inputs)?);
            }
            let context = context.as_ref().expect("initialized above");
            let active = &context.active;
            let mut declarations = Vec::new();
            let mut registers = Vec::new();
            let mut characteristic_charts = 0;
            let mut accounts = 0;
            for (kind, objects) in &active.root.children {
                if register_scope && kind == information::KIND {
                    for owner in objects {
                        registers.push(RetainedInformationRegister::parse(
                            &active.descriptor(wire_id(owner)?)?,
                        )?);
                    }
                    continue;
                }
                if kind_names(kind).is_none() || kind == document_journal_layout::KIND {
                    continue;
                }
                if kind == characteristic_chart_layout::KIND {
                    characteristic_charts = objects.len();
                } else if kind == account_chart_layout::KIND {
                    accounts = objects.len();
                }
                for owner in objects {
                    let owner = wire_id(owner)?;
                    let tree = active.descriptor(owner)?;
                    let facts = ObjectFacts::parse(kind, &tree)?;
                    let names = object_names(kind, &tree)?;
                    let prefix = format!(
                        "{}.{}.",
                        names.full_name,
                        ibcmd_restructure::service_cache::ATTRIBUTE_KIND
                    );
                    let direct_fields = names
                        .children
                        .into_iter()
                        .filter_map(|(path, identity)| {
                            path.strip_prefix(&prefix)
                                .filter(|name| !name.is_empty() && !name.contains('.'))
                                .map(|_| identity)
                        })
                        .collect::<Vec<_>>();
                    let id = wire_id(&facts.generated_type("Ref")?.type_id)?;
                    let displacement = if kind == calculation_layout::CHART_KIND
                        && facts.number("ActionPeriodUse")? == 1
                    {
                        Some((
                            u32::try_from(facts.number("CodeLength")?)?,
                            u32::try_from(facts.number("DescriptionLength")?)?,
                        ))
                    } else {
                        None
                    };
                    declarations.push((owner, kind.clone(), id, direct_fields, displacement));
                }
            }
            let reserved = crate::restructure::bootstrap::initial_post_constants_reservations(
                characteristic_charts,
                accounts,
            )?;
            let identities = active
                .metadata
                .iter()
                .chain(context.staged.metadata.iter())
                .chain(active.generated.keys())
                .chain(context.staged.generated.keys())
                .copied()
                .collect();
            (
                declarations,
                registers,
                u64::try_from(reserved)?,
                identities,
            )
        };
        let mut ledger = ReferenceLedger {
            tables: BTreeMap::new(),
            fields: BTreeMap::new(),
            post_constants_reservations,
            active_or_staged_identities,
            has_information_register: !registers.is_empty(),
        };
        let mut field_identities = BTreeSet::new();
        for (owner, kind, reference, attributes, displacement) in declarations {
            let entry = self.binding_id(reference)?;
            ensure!(
                wire_id(&entry.object)? == owner,
                "reference ledger owner differs"
            );
            let table = entry.table.context("reference ledger table absent")?;
            ensure!(
                ledger.tables.insert(table.number, table.sql).is_none(),
                "duplicate reference ledger table"
            );
            if kind == process_layout::BUSINESS_PROCESS {
                let point = self
                    .names
                    .number_of(&entry.object, process_layout::POINT_TABLE)
                    .context("reference ledger point absent")?;
                ensure!(
                    ledger
                        .tables
                        .insert(point, format!("{}{point}", process_layout::POINT_TABLE))
                        .is_none(),
                    "duplicate reference ledger point table"
                );
            }
            if let Some((code_length, description_length)) = displacement {
                let number = self
                    .names
                    .number_of(&entry.object, calculation_layout::DISPLACEMENT_TABLE)
                    .context("reference ledger calculation displacement absent")?;
                let relation = format!("{}{number}", calculation_layout::DISPLACEMENT_TABLE);
                let position = self
                    .schema
                    .position(&relation)
                    .context("reference ledger displacement relation absent")?;
                let view = self.schema.view(position)?;
                let expected = ibcmd_restructure::schema::calculation_chart_entries(
                    table.number,
                    Some(number),
                    code_length,
                    description_length,
                    true,
                    &[],
                )?;
                ensure!(
                    view.number()? == number
                        && view.owner_name().is_empty()
                        && expected.last() == self.schema.tables().get(position)
                        && ledger.tables.insert(number, relation).is_none(),
                    "duplicate or inconsistent reference ledger displacement table"
                );
            }
            for id in attributes {
                ensure!(
                    field_identities.insert(wire_id(&id)?),
                    "duplicate direct field descriptor identity"
                );
                let field = unique(
                    self.names.entries_of(&id).filter(|entry| {
                        entry.kind == ibcmd_restructure::names::ATTRIBUTE_FIELD_KIND
                    }),
                    "reference ledger direct field binding",
                )?;
                ensure!(
                    ledger.fields.insert(field.number, table.number).is_none(),
                    "duplicate reference ledger field"
                );
            }
        }
        for register in registers {
            self.require_information_register(&register)?;
            let number = RetainedInformationRegister::allocation(
                self.names,
                &register.uuid,
                information::TABLE_KIND,
            )?;
            let sql = format!("{}{number}", information::TABLE_KIND);
            let position = self
                .schema
                .position(&sql)
                .context("register ledger table absent")?;
            ensure!(
                register.entry(self.names, |member| self.types(member))?
                    == self.schema.tables()[position]
                    && ledger.tables.insert(number, sql).is_none(),
                "register ledger logical table differs from the typed projection"
            );
            for (_, member) in register.members() {
                ensure!(
                    field_identities.insert(wire_id(&member.uuid)?),
                    "duplicate register ledger member identity"
                );
                let field = RetainedInformationRegister::allocation(
                    self.names,
                    &member.uuid,
                    ibcmd_restructure::names::ATTRIBUTE_FIELD_KIND,
                )?;
                ensure!(
                    ledger.fields.insert(field, number).is_none(),
                    "duplicate register ledger member allocation"
                );
            }
        }
        Ok(ledger)
    }

    pub(super) fn types(&self, attribute: &AttributeFacts) -> Result<Vec<TypeEntry>> {
        match type_entries(&attribute.pattern_node) {
            Ok(entries) => Ok(entries),
            Err(original) => {
                let entry = self
                    .binding(&attribute.pattern_node)
                    .with_context(|| original.to_string())?;
                let table = entry.table.context("validated reference has no table")?;
                let refs =
                    RefTables::default().with_table(&entry.object, &table.type_id, &table.sql);
                attribute_pattern_types(&attribute.name, &attribute.pattern_node, &refs)
            }
        }
    }

    pub(super) fn property(
        &self,
        attribute: &AttributeFacts,
        field: &TypeEntry,
        nullable: bool,
    ) -> Result<String> {
        if field.tag != REFERENCE_TAG && field.tag != COMPOSITE_DISCRIMINATOR_TAG {
            return xdto::property_line(field, &attribute.name, nullable);
        }
        let entry = if field.tag == COMPOSITE_DISCRIMINATOR_TAG {
            self.mssql_s1g_binding(&attribute.pattern_node)?
        } else {
            self.binding(&attribute.pattern_node)?
        };
        let names = RefNames::build(&NamesTables {
            entries: vec![entry],
            rest: Vec::new(),
        });
        let line = attribute_property(&attribute.name, &attribute.pattern_node, nullable, &names)?;
        Ok(line
            .strip_prefix("\t\t\t")
            .and_then(|line| line.strip_suffix("\r\n"))
            .context("native XDTO property has invalid line framing")?
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_descriptor_graph_overlay_requires_exact_staged_bytes() -> Result<()> {
        let root = Uuid::from_u128(1);
        let host = Uuid::from_u128(2);
        let target = Uuid::from_u128(3);
        let old = BTreeMap::from([
            (root.to_string(), vec![1]),
            (host.to_string(), vec![2]),
            (target.to_string(), vec![3]),
        ]);
        let stage = BTreeMap::from([(host.to_string(), vec![4])]);
        let active = DescriptorGraph::indexed_rows(&old)?;
        let names = BTreeSet::from([host.to_string(), "deleted".into()]);
        let result = effective_descriptor_rows(&active, &names, &stage)?;
        assert_eq!(
            result,
            BTreeMap::from([
                (root, &old[&root.to_string()]),
                (host, &stage[&host.to_string()]),
                (target, &old[&target.to_string()])
            ])
        );
        let mut missing = names.clone();
        missing.insert(target.to_string());
        assert!(effective_descriptor_rows(&active, &missing, &stage).is_err());
        assert!(effective_descriptor_rows(&active, &BTreeSet::new(), &stage).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "requires an explicitly selected retained native public infobase"]
    fn read_only_descriptor_graph_census() -> Result<()> {
        let path = std::env::var_os("IBCMD_RS_REFERENCE_GRAPH_READ_ONLY_FILE")
            .context("provide a retained public infobase file")?;
        let mut db = ibcmd_filedb::FileDb::open(std::path::Path::new(&path))?;
        let mut parts = db.config_rows("CONFIG")?;
        parts.sort_by(|a, b| (&a.file_name, a.part_no).cmp(&(&b.file_name, b.part_no)));
        let mut rows = BTreeMap::<String, Vec<u8>>::new();
        for row in parts {
            rows.entry(row.file_name).or_default().extend(row.binary);
        }
        let pointer = rows.remove("root").context("native CONFIG root absent")?;
        let configuration = parse_root_plain(&inflate_complete_row(&pointer)?)?;
        rows.retain(|name, _| Uuid::parse_str(name).is_ok());
        let graph = DescriptorGraph::read(&rows, wire_id(&configuration.configuration_uuid)?)?;
        ensure!(
            !graph.descriptors.is_empty(),
            "native descriptor graph is empty"
        );
        println!(
            "{} descriptor rows, {} metadata identities, {} generated identities",
            graph.descriptors.len(),
            graph.metadata.len(),
            graph.generated.len()
        );
        Ok(())
    }
}
