//! Initial tables and caches, built from the complete staged metadata traversal.

use super::exchange_plans::{DISTRIBUTED_REGISTER_KIND, ExchangePlan, NODE_KIND};
use crate::metadata_model::brace::{Brace, NIL_UUID};
use crate::restructure::caches::{
    facts::tabular_class,
    help_props::HelpProps,
    members::catalog_attribute_nullable,
    names_tables::{NamesTables, NewTable},
    order::iteration_order,
    owner_map::{Entry as OwnerEntry, OwnerMap},
    plan::{
        catalog_shape, document_shape, enum_type_slots, reference_type_slots, rows, section_entry,
    },
    root::{class_of_kind, collections, kind_of_class},
    synonyms::Synonyms,
    type_index::{Entry, Section, TypeIndex},
    type_sets::TypeSets,
    xdto_types::{
        Family, InitialEnumeration, InitialObject, RefNames, XdtoModel, attribute_property,
        document_standard_properties, exchange_plan_standard_properties, section_property_line,
        section_row_block, standard_properties,
    },
};
use crate::restructure::{
    common::{COMMON_ATTRIBUTE_CLASS, CommonAttributes},
    create,
    names::DbNames,
    object::ObjectKind,
    plan::{Inputs, Running, StagedImage},
    schema::{DbSchema, PhysicalTable},
};
use anyhow::{Context as _, Result, ensure};
use ibcmd_restructure::{
    initial::InitialDateTime,
    schema::{external_data_source_layout, initial_cache_phases, integration_service_layout},
    service_cache::{
        CONSTANT_TABLE_KIND, CONSTANT_VALUE_KIND, CONSTANTS_GROUP_KIND, WebSocketClientLayout,
        filter_service_cache::BY_FIELD_KIND,
    },
};
use std::collections::BTreeMap;

pub(super) struct PhysicalBootstrap {
    pub schema: DbSchema,
    pub names: DbNames,
    pub tables: Vec<PhysicalTable>,
    pub initial_rows: Vec<ibcmd_restructure::initial::InitialTableRows>,
}

pub(super) struct PhysicalInput<'a, 'b> {
    pub staged: &'a BTreeMap<String, &'b Vec<u8>>,
    pub root: &'a Brace,
    pub root_row: &'a [u8],
    pub enumerations: &'a [super::enumerations::Enumeration],
    pub exchange_plans: &'a [ExchangePlan],
    pub scheduled_jobs: &'a [super::scheduled_jobs::Job],
    pub bots: &'a [String],
    pub constants: &'a [super::constants::Constant],
    pub sequences: &'a [super::sequences::Sequence],
    pub journals: &'a [super::document_journals::Journal],
    pub nonpersistent: &'a [super::nonpersistent::Nonpersistent],
    pub information_registers: &'a [super::information_registers::InformationRegister],
    pub accumulation_registers: &'a [super::accumulation_registers::AccumulationRegister],
    pub calculation_charts: &'a [super::calculation_families::Chart],
    pub calculation_registers: &'a [super::calculation_families::Register],
    pub characteristic_charts: &'a [super::characteristic_charts::Chart],
    pub account_charts: &'a [super::account_charts::AccountChart],
    pub business_task: &'a [super::business_task::Owner],
    pub accounting_registers: &'a [super::accounting_registers::AccountingRegister],
    pub functional_options: &'a [super::functional_options::FunctionalOption],
    pub configuration_uuid: &'a str,
    pub node_clock: Option<InitialDateTime>,
    pub publication_identity: uuid::Uuid,
    pub generated_owners: Vec<super::generated_types::Generated>,
    pub external_graphs: &'a [super::nested_external_sources::Graph],
    pub filter_owners: &'a [super::filter_criteria::Filter],
}

fn allocate_bots(bots: &[String], running: &mut Running) -> Result<()> {
    for id in bots {
        running.allocate(id, ibcmd_restructure::schema::bot_queue::TABLE_KIND)?;
    }
    Ok(())
}

fn append_bot_queues(
    bots: &[String],
    names: &DbNames,
    schema: &mut DbSchema,
    tables: &mut Vec<PhysicalTable>,
) -> Result<()> {
    for id in bots {
        let number = names
            .number_of(id, ibcmd_restructure::schema::bot_queue::TABLE_KIND)
            .context("initial Bot queue DBNames allocation missing")?;
        let entry = ibcmd_restructure::schema::bot_queue_entry(number)?;
        tables.extend(ibcmd_restructure::schema::physical_tables(
            &ibcmd_restructure::schema::TableView::new(&entry)?,
        )?);
        schema.append_initial(entry)?;
    }
    Ok(())
}

fn allocate_external_parameters(running: &mut Running) -> Result<()> {
    running.allocate(NIL_UUID, external_data_source_layout::PARAMETERS_TABLE_KIND)?;
    Ok(())
}

fn append_external_parameters(
    names: &DbNames,
    schema: &mut DbSchema,
    tables: &mut Vec<PhysicalTable>,
) -> Result<()> {
    let number = names
        .number_of(NIL_UUID, external_data_source_layout::PARAMETERS_TABLE_KIND)
        .context("initial external parameter DBNames allocation missing")?;
    let entry = ibcmd_restructure::schema::external_data_source_parameters_entry(number)?;
    tables.extend(ibcmd_restructure::schema::physical_tables(
        &ibcmd_restructure::schema::TableView::new(&entry)?,
    )?);
    schema.append_initial(entry)?;
    Ok(())
}

fn allocate_integration_services(owners: &[String], running: &mut Running) -> Result<()> {
    for owner in owners {
        for relation in &integration_service_layout::RELATIONS {
            running.allocate(owner, relation.kind)?;
        }
    }
    Ok(())
}

/// Allocate a common field exactly once, at the first applying physical
/// owner's member phase. The owner determines placement, not the common
/// attribute collection's position in the root.
fn allocate_first_shared_fields(
    owner: &str,
    running: &mut Running,
    common: &CommonAttributes,
) -> Result<()> {
    for field in common.applying(owner) {
        if running.names_after.number_of(&field.uuid, "Fld").is_none() {
            running.allocate(&field.uuid, "Fld")?;
        }
    }
    Ok(())
}

fn append_integration_services(
    owners: &[String],
    names: &DbNames,
    schema: &mut DbSchema,
    tables: &mut Vec<PhysicalTable>,
) -> Result<()> {
    for owner in owners {
        let mut numbers = [0; integration_service_layout::RELATIONS.len()];
        for (number, relation) in numbers
            .iter_mut()
            .zip(&integration_service_layout::RELATIONS)
        {
            *number = names
                .number_of(owner, relation.kind)
                .context("initial IntegrationService relation DBNames allocation missing")?;
        }
        for entry in ibcmd_restructure::schema::integration_service_entries(numbers)? {
            tables.extend(ibcmd_restructure::schema::physical_tables(
                &ibcmd_restructure::schema::TableView::new(&entry)?,
            )?);
            schema.append_initial(entry)?;
        }
    }
    Ok(())
}

pub(super) fn build(
    input: PhysicalInput<'_, '_>,
    mut names: DbNames,
    mut schema: DbSchema,
    service: &mut BTreeMap<&'static str, Vec<u8>>,
    consumed: &super::owned_forms::ConsumedForms<'_>,
    commands: &super::command_groups::PhysicalCommands,
    templates: &super::resources::PhysicalTemplates,
) -> Result<PhysicalBootstrap> {
    let PhysicalInput {
        staged,
        root,
        root_row,
        enumerations,
        exchange_plans,
        scheduled_jobs,
        bots,
        constants,
        sequences,
        journals,
        nonpersistent,
        information_registers,
        accumulation_registers,
        calculation_charts,
        calculation_registers,
        characteristic_charts,
        account_charts,
        business_task,
        accounting_registers,
        functional_options,
        configuration_uuid,
        node_clock,
        publication_identity,
        generated_owners,
        external_graphs,
        filter_owners,
    } = input;
    let has_external_parameters = generated_owners
        .iter()
        .any(super::generated_types::Generated::needs_external_parameters);
    let external_allocations = external_graphs.iter().try_fold(0usize, |n, g| {
        n.checked_add(g.allocation_count())
            .context("EDS virtual name count overflow")
    })?;
    let image = StagedImage {
        new_files: staged.keys().cloned().collect(),
        new_descriptors: staged
            .iter()
            .filter(|(name, _)| uuid::Uuid::parse_str(name).is_ok())
            .map(|(name, row)| (name.clone(), (*row).clone()))
            .collect(),
        ..Default::default()
    };
    let created = create::find_created(&image)?;
    let all = collections(root);
    let websocket_reservation = all.iter().any(|collection| {
        collection.class == WebSocketClientLayout::FAMILY_UUID
            && WebSocketClientLayout::reserves_initial_constants_group(collection.objects.len())
    });
    let integration_services = all
        .iter()
        .find(|collection| {
            kind_of_class(&collection.class) == Some(integration_service_layout::KIND)
        })
        .map(|collection| collection.objects.as_slice())
        .unwrap_or_default();
    // Native multi-owner controls establish consecutive per-owner triplets
    // in root collection order, independent of the generated-type hash order.
    let integration_allocations = integration_services
        .len()
        .checked_mul(integration_service_layout::RELATIONS.len())
        .context("initial IntegrationService allocation count overflow")?;
    let common_order = all
        .iter()
        .find(|collection| collection.class == COMMON_ATTRIBUTE_CLASS)
        .map(|collection| collection.objects.as_slice())
        .unwrap_or_default();
    let common = CommonAttributes::descriptors_from_rows(common_order, &|id| {
        image.new_descriptors.get(id).and_then(|row| {
            crate::metadata_model::brace::parse_row_strict(&crate::restructure::plan::row_bytes(
                row,
            ))
            .ok()
        })
    })?;
    for attribute in &common.attributes {
        ensure!(
            !attribute.separates_data
                && attribute
                    .content
                    .keys()
                    .all(|id| created.iter().any(|owner| owner.uuid == *id)
                        || exchange_plans.iter().any(|owner| owner.facts.uuid == *id)
                        || sequences.iter().any(|owner| owner.header.uuid == *id)
                        || journals.iter().any(|owner| owner.header.uuid == *id)
                        || information_registers
                            .iter()
                            .any(|owner| owner.header.uuid == *id)
                        || accumulation_registers
                            .iter()
                            .any(|owner| owner.header.uuid == *id)
                        || characteristic_charts
                            .iter()
                            .any(|owner| owner.facts.uuid == *id)
                        || account_charts.iter().any(|owner| owner.facts.uuid == *id)
                        || calculation_charts
                            .iter()
                            .any(|owner| owner.facts.uuid == *id)
                        || calculation_registers
                            .iter()
                            .any(|owner| owner.header.uuid == *id)
                        || business_task.iter().any(|owner| owner.header.uuid == *id)
                        || accounting_registers
                            .iter()
                            .any(|owner| owner.header.uuid == *id)),
            "initial common attribute use map has an unrepresented owner or data-separation effect"
        );
    }
    for sequence in sequences {
        sequence.bind(&created)?;
    }
    for journal in journals {
        journal.bind(&created)?;
    }
    for register in information_registers {
        register.bind(&created, &common)?;
    }
    for register in accumulation_registers {
        register.bind(&created, &common)?;
    }
    for chart in characteristic_charts {
        chart.bind(&common)?;
    }
    for chart in account_charts {
        chart.bind(&common)?;
    }
    for chart in calculation_charts {
        chart.bind(&common)?;
    }
    for register in calculation_registers {
        register.bind(calculation_charts, &created, &common)?;
    }
    super::business_task::bind(business_task, &common)?;
    for register in accounting_registers {
        register.bind(account_charts, &created, &common)?;
    }
    if created.is_empty()
        && enumerations.is_empty()
        && exchange_plans.is_empty()
        && constants.is_empty()
        && information_registers.is_empty()
        && accumulation_registers.is_empty()
        && calculation_charts.is_empty()
        && calculation_registers.is_empty()
        && characteristic_charts.is_empty()
        && account_charts.is_empty()
        && business_task.is_empty()
        && accounting_registers.is_empty()
    {
        ensure!(
            functional_options.is_empty(),
            "functional option location has no represented physical store"
        );
        let filter_content = super::filter_criteria::bind_content(filter_owners, &created)?;
        if !scheduled_jobs.is_empty()
            || !bots.is_empty()
            || !integration_services.is_empty()
            || !filter_owners.is_empty()
            || websocket_reservation
            || generated_owners
                .iter()
                .any(super::generated_types::Generated::needs_constants_name)
        {
            let next = names
                .max
                .checked_add(1)
                .context("DBNames counter exhausted")?;
            next.checked_add(
                u64::try_from(scheduled_jobs.len())?
                    .checked_add(u64::try_from(bots.len())?)
                    .context("initial Bot allocation count overflow")?
                    .checked_add(u64::from(has_external_parameters))
                    .context("initial external parameter allocation count overflow")?
                    .checked_add(u64::try_from(external_allocations)?)
                    .context("initial EDS name allocation overflow")?
                    .checked_add(u64::try_from(integration_allocations)?)
                    .context("initial IntegrationService allocation count overflow")?
                    .checked_add(1)
                    .context("initial allocation count overflow")?,
            )
            .filter(|end| *end <= i64::MAX as u64)
            .context("initial DBNames counter overflow")?;
            let mut running = Running {
                next,
                names_after: names,
            };
            super::nested_external_sources::allocate_in_native_order(
                external_graphs,
                &mut running,
            )?;
            if has_external_parameters {
                allocate_external_parameters(&mut running)?;
            }
            allocate_integration_services(integration_services, &mut running)?;
            allocate_bots(bots, &mut running)?;
            for job in scheduled_jobs {
                running.allocate(&job.uuid, super::scheduled_jobs::TABLE_KIND)?;
            }
            allocate_constants_name(&mut running)?;
            names = running.names_after;
        }
        if !generated_owners.is_empty() || !filter_owners.is_empty() || !nonpersistent.is_empty() {
            let mut sections = Vec::new();
            let mut sets = TypeSets::parse(&service[rows::TYPE_SETS])?;
            if !filter_owners.is_empty() {
                let mut table_names = NamesTables::parse(&service[rows::NAMES_TABLES])?;
                let mut synonyms = Synonyms::parse(&service[rows::SYNONYMS])?;
                super::filter_criteria::append(
                    filter_owners,
                    &filter_content,
                    &all,
                    &mut sections,
                    &mut table_names,
                    &mut synonyms,
                    service,
                )?;
                service.insert(rows::NAMES_TABLES, table_names.render());
                service.insert(rows::SYNONYMS, synonyms.render());
            }
            super::nonpersistent::append_type_index(nonpersistent, &all, &mut sections)?;
            super::generated_types::append(generated_owners, &all, &mut sections, &mut sets)?;
            super::nested_external_sources::append_types(external_graphs, &mut sections)?;
            service.insert(rows::TYPE_INDEX, ordered_type_index(sections)?.render());
            service.insert(rows::TYPE_SETS, sets.render());
        }
        let mut tables = Vec::new();
        super::nested_external_sources::append_no_physical(external_graphs, &names, service)?;
        let mut initial_rows = Vec::new();
        if has_external_parameters {
            append_external_parameters(&names, &mut schema, &mut tables)?;
        }
        append_integration_services(integration_services, &names, &mut schema, &mut tables)?;
        append_bot_queues(bots, &names, &mut schema, &mut tables)?;
        super::scheduled_jobs::append_tables(
            scheduled_jobs,
            &names,
            publication_identity,
            &mut schema,
            &mut tables,
            &mut initial_rows,
        )?;
        return Ok(PhysicalBootstrap {
            schema,
            names,
            tables,
            initial_rows,
        });
    }
    // The complete first traversal is known. No one-per-kind incremental limitation applies.
    let mut keyed = Vec::new();
    for mut item in created {
        consumed.account_for_physical(&mut item)?;
        commands.account_for_physical(&mut item)?;
        templates.account_for_physical(&mut item)?;
        let class = class_of_kind(&item.facts.kind).context("unknown initial physical kind")?;
        let collection = all
            .iter()
            .find(|collection| collection.class == class)
            .context("physical object has no root collection")?;
        let position = collection
            .objects
            .iter()
            .position(|uuid| uuid == &item.uuid)
            .context("physical object is unlisted in its root collection")?;
        keyed.push(((item.kind, position), item));
    }
    keyed.sort_by_key(|(key, _)| *key);
    let created = keyed.into_iter().map(|(_, item)| item).collect::<Vec<_>>();
    let registration_owners = exchange_plans
        .iter()
        .flat_map(|plan| plan.content.iter().map(|(id, _)| id.as_str()))
        .collect::<std::collections::BTreeSet<_>>();
    ensure!(
        registration_owners
            .iter()
            .all(|id| created.iter().any(|owner| owner.uuid == *id)),
        "initial exchange plan content includes a family without measured change-registration schema"
    );
    let filter_content = super::filter_criteria::bind_content(filter_owners, &created)?;
    let additional_document_indexes = |item: &create::Created| {
        item.members
            .attributes
            .iter()
            .filter(|member| {
                item.kind == ObjectKind::Document
                    && member.indexing.unwrap_or(0) == 0
                    && filter_content.indexes.contains(&member.uuid)
            })
            .count()
    };
    let common_allocations = common
        .attributes
        .iter()
        .try_fold(0usize, |count, attribute| {
            let field = created
                .iter()
                .any(|owner| attribute.applies_to(&owner.uuid))
                || exchange_plans
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.facts.uuid))
                || sequences
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || journals
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || information_registers
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || accumulation_registers
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || characteristic_charts
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.facts.uuid))
                || account_charts
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.facts.uuid))
                || calculation_charts
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.facts.uuid))
                || calculation_registers
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || business_task
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid));
            let index = attribute.indexing != 0
                && (created.iter().any(|owner| {
                    owner.kind == ObjectKind::Document && attribute.applies_to(&owner.uuid)
                }) || exchange_plans
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.facts.uuid))
                    || journals
                        .iter()
                        .any(|owner| attribute.applies_to(&owner.header.uuid)));
            let sequence_index = attribute.indexing != 0
                && sequences
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid));
            let accumulation_index = attribute.indexing == 1
                && accumulation_registers
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid));
            count
                .checked_add(usize::from(field))?
                .checked_add(usize::from(index))?
                .checked_add(usize::from(sequence_index))?
                .checked_add(usize::from(accumulation_index))
        })
        .context("initial common attribute allocation overflow")?;
    let exchange_member_allocations = exchange_plans
        .iter()
        .try_fold(0usize, |count, item| {
            let count = count.checked_add(item.members.attributes.len())?;
            item.members
                .sections
                .iter()
                .try_fold(count, |count, section| {
                    count.checked_add(2)?.checked_add(section.attributes.len())
                })
        })
        .context("initial exchange plan member allocation overflow")?;
    let sequence_allocations = sequences
        .iter()
        .try_fold(0usize, |count, owner| {
            count.checked_add(2)?.checked_add(owner.dimensions.len())
        })
        .context("initial Sequence allocation overflow")?;
    let journal_allocations = journals
        .iter()
        .try_fold(0usize, |count, journal| {
            count.checked_add(journal.allocation_count()?)
        })
        .context("initial DocumentJournal allocation overflow")?;
    let information_register_allocations = information_registers
        .iter()
        .try_fold(0usize, |count, register| {
            count.checked_add(register.allocation_count()?)
        })
        .context("initial information register allocation overflow")?;
    let accumulation_register_allocations = accumulation_registers
        .iter()
        .try_fold(
            usize::from(
                accumulation_registers
                    .iter()
                    .any(|register| register.turnover()),
            ),
            |count, register| count.checked_add(register.allocation_count()?),
        )
        .context("initial accumulation register allocation overflow")?;
    let calculation_allocations = calculation_charts
        .iter()
        .try_fold(calculation_registers.len(), |count, chart| {
            count.checked_add(chart.allocation_count())
        })
        .context("initial calculation allocation count overflow")?;
    let business_allocations = business_task
        .iter()
        .try_fold(0usize, |count, owner| {
            count.checked_add(owner.allocation_count()?)
        })
        .context("initial process/task allocation overflow")?;
    let allocation_count = created
        .iter()
        .try_fold(1usize, |count, item| {
            let own = item.members.attributes.len();
            let section_slots = item
                .members
                .sections
                .iter()
                .try_fold(0usize, |count, section| {
                    count.checked_add(2)?.checked_add(section.attributes.len())
                });
            count
                .checked_add(1)?
                .checked_add(own)?
                .checked_add(section_slots?)?
                .checked_add(additional_document_indexes(item))?
                .checked_add(usize::from(item.kind == ObjectKind::Catalog))
        })
        .and_then(|count| count.checked_add(enumerations.len()))
        .and_then(|count| count.checked_add(exchange_plans.len()))
        .and_then(|count| count.checked_add(exchange_member_allocations))
        .and_then(|count| count.checked_add(registration_owners.len()))
        .and_then(|count| {
            count.checked_add(usize::from(
                exchange_plans.iter().any(|item| item.distributed),
            ))
        })
        .and_then(|count| count.checked_add(common_allocations))
        .and_then(|count| count.checked_add(scheduled_jobs.len()))
        .and_then(|count| count.checked_add(bots.len()))
        .and_then(|count| count.checked_add(constants.len().checked_mul(2)?))
        .and_then(|count| count.checked_add(sequence_allocations))
        .and_then(|count| count.checked_add(journal_allocations))
        .and_then(|count| count.checked_add(information_register_allocations))
        .and_then(|count| count.checked_add(usize::from(has_external_parameters)))
        .and_then(|count| count.checked_add(external_allocations))
        .and_then(|count| count.checked_add(integration_allocations))
        .and_then(|count| count.checked_add(accumulation_register_allocations))
        .and_then(|count| count.checked_add(calculation_allocations))
        // Every chart also advances the native shared counter without a
        // DBNames entry; this reservation is independent of member fields.
        .and_then(|count| count.checked_add(calculation_charts.len()))
        .and_then(|count| count.checked_add(characteristic_charts.len().checked_mul(2)?))
        .and_then(|count| count.checked_add(account_charts.len().checked_mul(2)?))
        .and_then(|count| count.checked_add(business_allocations))
        .and_then(|count| {
            accounting_registers
                .iter()
                .try_fold(count, |count, register| {
                    count.checked_add(register.allocation_count())
                })
        })
        .context("initial DBNames allocation count overflow")?;
    let next = names
        .max
        .checked_add(1)
        .context("DBNames counter exhausted")?;
    next.checked_add(allocation_count as u64)
        .filter(|end| *end <= i64::MAX as u64)
        .context("initial DBNames counter overflow")?;
    let mut running = Running {
        next,
        names_after: names,
    };
    super::nested_external_sources::allocate_in_native_order(external_graphs, &mut running)?;
    // First application allocates all main tables, then completes each
    // owner's attributes and sections before entering the next owner. The
    // incremental creation allocator has a separate, retained contract.
    for exchange in exchange_plans {
        running.allocate(&exchange.facts.uuid, NODE_KIND)?;
    }
    for chart in account_charts {
        chart.allocate_main(&mut running)?;
    }
    for item in &created {
        running.allocate(&item.uuid, item.kind.table_kind())?;
    }
    for enumeration in enumerations {
        running.allocate(
            &enumeration.facts.uuid,
            ibcmd_restructure::service_cache::ENUM_KIND,
        )?;
    }
    for chart in characteristic_charts {
        chart.allocate_main(&mut running)?;
    }
    for chart in calculation_charts {
        chart.allocate_main(&mut running)?;
    }
    for owner in business_task {
        owner.allocate_main(&mut running)?;
    }
    // Native allocates one global parameter table at the catalog/document
    // boundary, not per source root. This also covers a missing catalog or
    // document collection without disturbing either family's own order.
    let mut pending_external_parameters = has_external_parameters;
    for item in &created {
        if pending_external_parameters && item.kind == ObjectKind::Document {
            allocate_external_parameters(&mut running)?;
            pending_external_parameters = false;
        }
        for attribute in &item.members.attributes {
            running.allocate(&attribute.uuid, "Fld")?;
        }
        for attribute in common.applying(&item.uuid) {
            if running
                .names_after
                .number_of(&attribute.uuid, "Fld")
                .is_none()
            {
                running.allocate(&attribute.uuid, "Fld")?;
            }
        }
        for section in &item.members.sections {
            running.allocate(&section.uuid, "VT")?;
            running.allocate(&section.uuid, "LineNo")?;
            for attribute in &section.attributes {
                running.allocate(&attribute.uuid, "Fld")?;
            }
        }
        if item.kind == ObjectKind::Document {
            for member in &item.members.attributes {
                if member.indexing.unwrap_or(0) == 0
                    && filter_content.indexes.contains(&member.uuid)
                {
                    running.allocate(&member.uuid, BY_FIELD_KIND)?;
                }
            }
            for attribute in common.applying(&item.uuid) {
                if attribute.indexing != 0
                    && running
                        .names_after
                        .number_of(&attribute.uuid, BY_FIELD_KIND)
                        .is_none()
                {
                    running.allocate(&attribute.uuid, BY_FIELD_KIND)?;
                }
            }
        }
        if registration_owners.contains(item.uuid.as_str()) {
            running.allocate(&item.uuid, &format!("{}ChngR", item.kind.table_kind()))?;
        }
    }
    if pending_external_parameters {
        allocate_external_parameters(&mut running)?;
    }
    for journal in journals {
        journal.allocate(&mut running, &common)?;
    }
    allocate_integration_services(integration_services, &mut running)?;
    allocate_bots(bots, &mut running)?;
    for chart in calculation_charts {
        // Within the calculation chart member phase, shared fields precede
        // that owner's displacement relation, then the next chart is visited.
        allocate_first_shared_fields(&chart.facts.uuid, &mut running, &common)?;
        chart.allocate_displacement(&mut running)?;
    }
    for register in calculation_registers {
        register.allocate(&mut running)?;
    }
    // Account-chart member allocation follows calculation registers and
    // precedes accounting-register relations (the main accounts were earlier).
    for chart in account_charts {
        allocate_first_shared_fields(&chart.facts.uuid, &mut running, &common)?;
    }
    for register in accounting_registers {
        register.allocate(&mut running, &common)?;
    }
    for register in accounting_registers {
        register.allocate_option(&mut running)?;
    }
    for exchange in exchange_plans {
        for attribute in &exchange.members.attributes {
            running.allocate(&attribute.uuid, "Fld")?;
        }
        for attribute in common.applying(&exchange.facts.uuid) {
            if running
                .names_after
                .number_of(&attribute.uuid, "Fld")
                .is_none()
            {
                running.allocate(&attribute.uuid, "Fld")?;
            }
        }
        for section in &exchange.members.sections {
            running.allocate(&section.uuid, "VT")?;
            running.allocate(&section.uuid, "LineNo")?;
            for attribute in &section.attributes {
                running.allocate(&attribute.uuid, "Fld")?;
            }
        }
        for attribute in common.applying(&exchange.facts.uuid) {
            if attribute.indexing != 0
                && running
                    .names_after
                    .number_of(&attribute.uuid, BY_FIELD_KIND)
                    .is_none()
            {
                running.allocate(&attribute.uuid, BY_FIELD_KIND)?;
            }
        }
    }
    let distributed_register = exchange_plans
        .iter()
        .any(|item| item.distributed)
        .then(|| running.allocate(NIL_UUID, DISTRIBUTED_REGISTER_KIND))
        .transpose()?;
    for constant in constants {
        running.allocate(&constant.uuid, CONSTANT_TABLE_KIND)?;
        running.allocate(&constant.uuid, CONSTANT_VALUE_KIND)?;
    }
    for register in information_registers {
        register.allocate(&mut running, &common)?;
    }
    for register in accumulation_registers {
        register.allocate(&mut running, &common)?;
    }
    for register in accumulation_registers {
        register.allocate_option(&mut running)?;
    }
    for sequence in sequences {
        sequence.allocate(&mut running, &common)?;
    }
    for chart in characteristic_charts {
        allocate_first_shared_fields(&chart.facts.uuid, &mut running, &common)?;
    }
    for owner in business_task {
        owner.allocate_members(&mut running, &common)?;
    }
    for item in &created {
        if item.kind == ObjectKind::Catalog {
            running.reserve();
        }
    }
    for _ in calculation_charts {
        running.reserve();
    }
    for job in scheduled_jobs {
        running.allocate(&job.uuid, super::scheduled_jobs::TABLE_KIND)?;
    }
    // A first physical metadata traversal reserves the constants singleton name,
    // even with an empty Constants collection (four independent native probes).
    allocate_constants_name(&mut running)?;
    // Native characteristic/account chart reservations are later than the
    // constants-singleton entry, unlike the calculation chart reservation
    // before scheduled jobs. The remaining numbers have no DBNames row.
    for _ in 0..super::initial_post_constants_reservations(
        characteristic_charts.len(),
        account_charts.len(),
    )? {
        running.reserve();
    }
    let mut table_names = NamesTables::parse(&service[rows::NAMES_TABLES])?;
    for item in &created {
        let number = running
            .names_after
            .number_of(&item.uuid, item.kind.table_kind())
            .context("initial object has no table number")?;
        table_names.entries.push(
            NewTable {
                kind: &item.facts.kind,
                name: &item.facts.name,
                object: &item.uuid,
                table_number: number,
                ref_type_id: &item.facts.generated_type("Ref")?.type_id,
                predecessor: None,
                successor: None,
            }
            .entry()?,
        );
    }
    for enumeration in enumerations {
        let facts = &enumeration.facts;
        table_names.entries.push(
            NewTable {
                kind: &facts.kind,
                name: &facts.name,
                object: &facts.uuid,
                table_number: running
                    .names_after
                    .number_of(&facts.uuid, &facts.kind)
                    .context("initial enum has no table number")?,
                ref_type_id: &facts.generated_type("Ref")?.type_id,
                predecessor: None,
                successor: None,
            }
            .entry()?,
        );
    }
    for chart in characteristic_charts {
        chart.append_names(&running.names_after, &mut table_names)?;
    }
    for journal in journals {
        journal.append_names(&running.names_after, &mut table_names)?;
    }
    for register in information_registers {
        register.append_names(&running.names_after, &mut table_names)?;
    }
    for register in accumulation_registers {
        register.append_names(&running.names_after, &mut table_names)?;
    }
    for sequence in sequences {
        sequence.append_names(&running.names_after, &mut table_names)?;
    }
    for owner in business_task {
        owner.append_names(&running.names_after, &mut table_names)?;
    }
    for chart in account_charts {
        chart.append_names(&running.names_after, &mut table_names)?;
    }
    for register in accounting_registers {
        register.append_names(&running.names_after, &mut table_names)?;
    }
    for exchange in exchange_plans {
        let facts = &exchange.facts;
        table_names.entries.push(
            NewTable {
                kind: &facts.kind,
                name: &facts.name,
                object: &facts.uuid,
                table_number: running
                    .names_after
                    .number_of(&facts.uuid, NODE_KIND)
                    .context("initial exchange plan has no Node number")?,
                ref_type_id: &facts.generated_type("Ref")?.type_id,
                predecessor: None,
                successor: None,
            }
            .entry()?,
        );
    }
    let change_names = created
        .iter()
        .filter(|item| registration_owners.contains(item.uuid.as_str()))
        .map(|item| {
            Ok((
                item.facts.kind.as_str(),
                item.facts.name.as_str(),
                item.uuid.as_str(),
                running
                    .names_after
                    .number_of(&item.uuid, &format!("{}ChngR", item.kind.table_kind()))
                    .context("change-registration table has no number")?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    table_names.add_initial_changes(&change_names)?;
    super::constants::append_names(
        constants,
        &running.names_after,
        configuration_uuid,
        &mut table_names,
    )?;
    service.insert(rows::NAMES_TABLES, table_names.render());
    // Calculation references are needed for physical/XDTO binding before
    // the native final NamesTables phase, which follows FilterCriterion.
    let mut context_names = table_names.clone();
    for chart in calculation_charts {
        chart.append_names(&running.names_after, &mut context_names)?;
    }
    for register in calculation_registers {
        register.append_names(&running.names_after, &mut context_names)?;
    }
    let inputs = Inputs {
        root_row: root_row.to_vec(),
        staged: image,
        cache_rows: vec![(rows::NAMES_TABLES.to_owned(), context_names.render())],
        ..Default::default()
    };
    let context = create::context(&inputs)?;
    for sequence in sequences {
        sequence.validate_mapped_types(&created, &context.refs)?;
    }
    for option in functional_options {
        let mut store = None;
        if let Some(constant) = constants.iter().find(|item| item.uuid == option.location) {
            store = Some(super::constants::store_types(constant, &context.refs)?);
        }
        for register in information_registers {
            if let Some(value) = register.store_types(&option.location, &context.refs)? {
                ensure!(
                    store.replace(value).is_none(),
                    "functional option has ambiguous physical store"
                );
            }
        }
        for catalog in created
            .iter()
            .filter(|item| item.kind == ObjectKind::Catalog)
        {
            for member in catalog
                .members
                .attributes
                .iter()
                .filter(|member| member.uuid == option.location)
            {
                let types = crate::restructure::entry::attribute_types(member, &context.refs)?;
                ensure!(
                    store.replace(types).is_none(),
                    "functional option has ambiguous physical store"
                );
            }
        }
        super::functional_option_stores::validate_location_types(
            &store.context("functional option location has no represented physical store")?,
            option.has_visibility_content(),
        )?;
    }
    let mut tables = vec![];
    let mut pending_external_parameters = has_external_parameters;
    for item in &created {
        if pending_external_parameters && item.kind == ObjectKind::Document {
            append_external_parameters(&running.names_after, &mut schema, &mut tables)?;
            pending_external_parameters = false;
        }
        let (object, mut entry) = create::plan_initial_created(
            &running,
            &schema,
            &context,
            item,
            &filter_content.indexes,
        )?;
        super::additional_indexes::append(staged, &running.names_after, item, &mut entry)?;
        schema.insert_rebuilt(entry);
        tables.extend(object.tables.into_iter().map(|table| table.table));
        if registration_owners.contains(item.uuid.as_str()) {
            let main_kind = item.kind.table_kind();
            let main_number = running
                .names_after
                .number_of(&item.uuid, main_kind)
                .context("change-registration owner table missing")?;
            let number = running
                .names_after
                .number_of(&item.uuid, &format!("{main_kind}ChngR"))
                .context("change-registration number missing")?;
            let entry = ibcmd_restructure::schema::reference_change_entry(
                number,
                &format!("{main_kind}{main_number}"),
                main_kind,
            )?;
            tables.extend(ibcmd_restructure::schema::physical_tables(
                &ibcmd_restructure::schema::TableView::new(&entry)?,
            )?);
            schema.insert_rebuilt(entry);
        }
    }
    if pending_external_parameters {
        append_external_parameters(&running.names_after, &mut schema, &mut tables)?;
    }
    let mut journal_patterns = Vec::new();
    for journal in journals {
        journal.append_tables(
            &running.names_after,
            &context,
            &created,
            &mut schema,
            &mut tables,
            &mut journal_patterns,
        )?;
    }
    append_integration_services(
        integration_services,
        &running.names_after,
        &mut schema,
        &mut tables,
    )?;
    append_bot_queues(bots, &running.names_after, &mut schema, &mut tables)?;
    for chart in calculation_charts {
        chart.append_tables(
            &running.names_after,
            &context.refs,
            &context.common,
            &mut schema,
            &mut tables,
        )?;
    }
    for register in calculation_registers {
        register.append_tables(
            &running.names_after,
            &context,
            &created,
            &mut schema,
            &mut tables,
        )?;
    }
    let mut initial_rows = Vec::new();
    for chart in account_charts {
        chart.append_tables(
            &running.names_after,
            &context.refs,
            &context.common,
            &mut schema,
            &mut tables,
        )?;
    }
    for register in accounting_registers {
        register.append_tables(
            &running.names_after,
            &context.refs,
            &context.common,
            &created,
            &mut schema,
            &mut tables,
        )?;
    }
    for register in accounting_registers {
        register.append_option(
            &running.names_after,
            &mut schema,
            &mut tables,
            &mut initial_rows,
        )?;
    }
    for exchange in exchange_plans {
        let number = running
            .names_after
            .number_of(&exchange.facts.uuid, NODE_KIND)
            .context("initial Node number is missing")?;
        let generated = exchange.node(
            number,
            publication_identity,
            node_clock
                .context("exchange plan first publication needs the backend's record clock")?,
            &running.names_after,
            &context,
        )?;
        tables.extend(ibcmd_restructure::schema::physical_tables(
            &ibcmd_restructure::schema::TableView::new(&generated.schema_entry)?,
        )?);
        schema.insert_rebuilt(generated.schema_entry);
        initial_rows.push(generated.records);
    }
    if let Some(number) = distributed_register {
        let entry = ibcmd_restructure::schema::configuration_change_entry(number)?;
        tables.extend(ibcmd_restructure::schema::physical_tables(
            &ibcmd_restructure::schema::TableView::new(&entry)?,
        )?);
        schema.append_initial(entry)?;
    }
    // Native serializes the Node/distributed relations before enumerations
    // even though their main numbers belong to the shared owner walk.
    for enumeration in enumerations {
        let number = running
            .names_after
            .number_of(&enumeration.facts.uuid, &enumeration.facts.kind)
            .context("initial enum has no table number")?;
        let ids = enumeration
            .values
            .iter()
            .map(|value| Ok(*uuid::Uuid::parse_str(&value.uuid)?.as_bytes()))
            .collect::<Result<Vec<_>>>()?;
        let generated = ibcmd_restructure::initial::enumeration(number, &ids)?;
        schema.append_initial(generated.schema_entry)?;
        tables.push(generated.records.definition().clone());
        initial_rows.push(generated.records);
    }
    super::constants::append_tables(
        constants,
        &running.names_after,
        &context.refs,
        &mut schema,
        &mut tables,
        &mut initial_rows,
    )?;
    for register in information_registers {
        register.append_tables(
            &running.names_after,
            &context.refs,
            &created,
            &context.common,
            &mut schema,
            &mut tables,
        )?;
    }
    let mut first_turnover = true;
    for register in accumulation_registers {
        register.append_tables(
            &running.names_after,
            &context,
            &created,
            first_turnover,
            &mut schema,
            &mut tables,
        )?;
        if register.turnover() {
            first_turnover = false;
        }
    }
    for register in accumulation_registers {
        register.append_option(
            &running.names_after,
            &mut schema,
            &mut tables,
            &mut initial_rows,
        )?;
    }
    for sequence in sequences {
        sequence.append_tables(
            &running.names_after,
            &context.refs,
            &context.common,
            &mut schema,
            &mut tables,
        )?;
    }
    for chart in characteristic_charts {
        chart.append_tables(
            &running.names_after,
            &context.refs,
            &context.common,
            &mut schema,
            &mut tables,
        )?;
    }
    for owner in business_task {
        owner.append_tables(
            business_task,
            &running.names_after,
            &context,
            &mut schema,
            &mut tables,
            &mut initial_rows,
        )?;
    }
    super::scheduled_jobs::append_tables(
        scheduled_jobs,
        &running.names_after,
        publication_identity,
        &mut schema,
        &mut tables,
        &mut initial_rows,
    )?;
    let mut sections = Vec::new();
    let mut owner_entries = Vec::new();
    let mut help = HelpProps::parse(&service[rows::HELP_PROPS])?;
    let global_help = std::mem::take(&mut help.entries);
    let mut sets = TypeSets::parse(&service[rows::TYPE_SETS])?;
    let mut synonyms = Synonyms::parse(&service[rows::SYNONYMS])?;
    let mut xdto = Vec::new();
    let refs = RefNames::build(&context_names).with_defined_types(&context.refs);
    // Native publishes BusinessProcess/Point and Task types before account
    // charts, exchange plans, and ordinary reference owners in both passes.
    for owner in business_task {
        xdto.push(owner.xdto(business_task, &context.refs, &refs, &context.common)?);
    }
    for chart in account_charts {
        xdto.push(chart.xdto(&common, &refs)?);
    }
    super::account_charts::append_caches(
        account_charts,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
        &mut help,
    )?;
    super::accounting_registers::append_caches(
        accounting_registers,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
    )?;
    let exchange_section = if !exchange_plans.is_empty() {
        service.insert(
            ibcmd_restructure::service_cache::CACHE_C77BC206,
            super::exchange_plans::content_cache(exchange_plans)?,
        );
        let order = iteration_order(exchange_plans.iter().map(|item| item.facts.uuid.as_str()))?;
        Some(Section {
            class: class_of_kind(super::exchange_plans::KIND)
                .context("exchange plan class")?
                .to_owned(),
            entries: order
                .into_iter()
                .map(|id| {
                    let facts = &exchange_plans
                        .iter()
                        .find(|item| item.facts.uuid == id)
                        .context("exchange plan type-index owner missing")?
                        .facts;
                    Ok(Entry {
                        object: facts.uuid.clone(),
                        types: reference_type_slots(facts)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?,
        })
    } else {
        None
    };
    for exchange in exchange_plans {
        let facts = &exchange.facts;
        sets.add_object(
            &facts.kind,
            &reference_type_slots(facts)?
                .into_iter()
                .map(|slot| (slot.index, slot.type_id))
                .collect::<Vec<_>>(),
        )?;
        help.entries.push(HelpProps::exchange_plan_entry(facts)?);
        for property in [
            "ListPresentation",
            "ExtendedListPresentation",
            "ObjectPresentation",
            "ExtendedObjectPresentation",
            "Explanation",
        ] {
            let pairs = facts.localized(property)?;
            if !pairs.is_empty() {
                synonyms.add_initial_object(property, &facts.uuid, &pairs, &all, &kind_of_class)?;
            }
        }
        let mut attribute_lines = Vec::new();
        for attribute in &exchange.members.attributes {
            attribute_lines.push(attribute_property(
                &attribute.name,
                &attribute.pattern,
                false,
                &refs,
            )?);
        }
        for attribute in common.applying(&facts.uuid) {
            attribute_lines.push(attribute_property(
                &attribute.name,
                &attribute.pattern,
                false,
                &refs,
            )?);
        }
        ensure!(
            facts.sections.len() == exchange.members.sections.len()
                && facts
                    .sections
                    .iter()
                    .zip(&exchange.members.sections)
                    .all(|(facts, members)| facts.uuid == members.uuid),
            "exchange plan section facts and members disagree"
        );
        let mut section_blocks = Vec::new();
        for section in &exchange.members.sections {
            attribute_lines.push(section_property_line(
                Family::ExchangePlan,
                &facts.name,
                &section.name,
                section.line_number_length,
            ));
            let lines = section
                .attributes
                .iter()
                .map(|attribute| {
                    attribute_property(&attribute.name, &attribute.pattern, false, &refs)
                })
                .collect::<Result<Vec<_>>>()?;
            section_blocks.push(section_row_block(
                Family::ExchangePlan,
                &facts.name,
                &section.name,
                &lines,
            ));
        }
        xdto.push(InitialObject {
            family: Family::ExchangePlan,
            name: &facts.name,
            standard_lines: exchange_plan_standard_properties(&facts.name),
            attribute_lines,
            section_blocks,
        });
    }
    for object_kind in [ObjectKind::Catalog, ObjectKind::Document] {
        let kind = object_kind.metadata_kind();
        let items = created
            .iter()
            .filter(|item| item.kind == object_kind)
            .collect::<Vec<_>>();
        if items.is_empty() {
            continue;
        }
        let insertion = items
            .iter()
            .map(|item| item.uuid.as_str())
            .collect::<Vec<_>>();
        let order = iteration_order(insertion.iter().copied())?;
        let entries = order
            .into_iter()
            .map(|uuid| {
                let item = items
                    .iter()
                    .find(|item| item.uuid == uuid)
                    .expect("input object");
                Ok(Entry {
                    object: item.uuid.clone(),
                    types: reference_type_slots(&item.facts)?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        sections.push(Section {
            class: class_of_kind(kind).context("physical class")?.to_owned(),
            entries,
        });
        let nested = items
            .iter()
            .flat_map(|item| item.facts.sections.iter())
            .collect::<Vec<_>>();
        if !nested.is_empty() {
            let order = iteration_order(nested.iter().map(|section| section.uuid.as_str()))?;
            sections.push(Section {
                class: tabular_class(kind)
                    .context("physical tabular class")?
                    .to_owned(),
                entries: order
                    .into_iter()
                    .map(|uuid| {
                        section_entry(
                            nested
                                .iter()
                                .find(|section| section.uuid == uuid)
                                .expect("input tabular section"),
                        )
                    })
                    .collect(),
            });
        }
        for item in items {
            let facts = &item.facts;
            let types = reference_type_slots(facts)?
                .into_iter()
                .map(|slot| (slot.index, slot.type_id))
                .collect::<Vec<_>>();
            sets.add_object(kind, &types)?;
            for property in [
                "ListPresentation",
                "ExtendedListPresentation",
                "ObjectPresentation",
                "ExtendedObjectPresentation",
                "Explanation",
            ] {
                let pairs = facts.localized(property)?;
                if !pairs.is_empty() {
                    synonyms.add_initial_object(
                        property,
                        &facts.uuid,
                        &pairs,
                        &all,
                        &kind_of_class,
                    )?;
                }
            }
            let (family, standard_lines) = if object_kind == ObjectKind::Catalog {
                owner_entries.push(OwnerEntry {
                    object: facts.uuid.clone(),
                    owners: facts.references("Owners")?,
                });
                help.entries.push(HelpProps::catalog_entry(
                    facts,
                    super::resources::has_help(staged, kind, &facts.uuid),
                )?);
                (
                    Family::Catalog,
                    standard_properties(&facts.name, catalog_shape(facts)?),
                )
            } else {
                help.entries.push(HelpProps::document_entry(
                    facts,
                    super::resources::has_help(staged, kind, &facts.uuid),
                )?);
                (
                    Family::Document,
                    document_standard_properties(&facts.name, document_shape(facts)?),
                )
            };
            ensure!(
                facts.sections.len() == item.members.sections.len()
                    && facts
                        .sections
                        .iter()
                        .zip(&item.members.sections)
                        .all(|(facts, members)| facts.uuid == members.uuid),
                "tabular facts and members disagree"
            );
            let mut attribute_lines = Vec::new();
            for attribute in &item.members.attributes {
                let nullable = if object_kind == ObjectKind::Catalog {
                    let shape = catalog_shape(facts)?;
                    catalog_attribute_nullable(
                        shape.hierarchical,
                        shape.hierarchy_type,
                        attribute.usage,
                    )
                } else {
                    false
                };
                attribute_lines.push(attribute_property(
                    &attribute.name,
                    &attribute.pattern,
                    nullable,
                    &refs,
                )?);
            }
            for attribute in common.applying(&item.uuid) {
                attribute_lines.push(attribute_property(
                    &attribute.name,
                    &attribute.pattern,
                    false,
                    &refs,
                )?);
            }
            let mut section_blocks = Vec::new();
            for section in &item.members.sections {
                attribute_lines.push(section_property_line(
                    family,
                    &facts.name,
                    &section.name,
                    section.line_number_length,
                ));
                let lines = section
                    .attributes
                    .iter()
                    .map(|attribute| {
                        attribute_property(&attribute.name, &attribute.pattern, false, &refs)
                    })
                    .collect::<Result<Vec<_>>>()?;
                section_blocks.push(section_row_block(
                    family,
                    &facts.name,
                    &section.name,
                    &lines,
                ));
            }
            xdto.push(InitialObject {
                family,
                name: &facts.name,
                standard_lines,
                attribute_lines,
                section_blocks,
            });
        }
    }
    for chart in characteristic_charts {
        xdto.push(chart.xdto(&common, &refs)?);
    }
    super::characteristic_charts::append_caches(
        characteristic_charts,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
        &mut help,
    )?;
    let enum_section = if !enumerations.is_empty() {
        let order = iteration_order(enumerations.iter().map(|item| item.facts.uuid.as_str()))?;
        Some(Section {
            class: all
                .iter()
                .find(|collection| {
                    kind_of_class(&collection.class)
                        == Some(ibcmd_restructure::service_cache::ENUM_KIND)
                })
                .context("enum class")?
                .class
                .clone(),
            entries: order
                .into_iter()
                .map(|uuid| {
                    let item = enumerations
                        .iter()
                        .find(|item| item.facts.uuid == uuid)
                        .expect("input enumeration");
                    Ok(Entry {
                        object: uuid.to_owned(),
                        types: enum_type_slots(&item.facts)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?,
        })
    } else {
        None
    };
    // The integrated Register/Sequence/Report/Enum controls distinguish
    // the native section insertion history after the ninth-key rehash.
    super::information_registers::append_caches(
        information_registers,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
        &mut help.entries,
    )?;
    // The generated-type class walk inserts Sequence before AccumulationRegister,
    // unlike the physical allocation, NamesTables and XDTO walks.
    super::sequences::append_caches(sequences, &mut sections, &mut sets)?;
    super::accumulation_registers::append_caches(
        accumulation_registers,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
    )?;
    super::business_task::append_caches(
        business_task,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
        &mut help.entries,
    )?;
    super::document_journals::append_caches(
        journals,
        &journal_patterns,
        &all,
        &mut sections,
        &mut synonyms,
        service,
    )?;
    if !sequences.is_empty() || !journals.is_empty() {
        use ibcmd_restructure::brace::serialize_row;
        use ibcmd_restructure::service_cache::CACHE_59274B8D;
        let mut relations = vec![
            Brace::num(0),
            Brace::atom(
                sequences
                    .len()
                    .checked_add(journals.len())
                    .context("document relationship count overflow")?,
            ),
        ];
        relations.extend(sequences.iter().map(|item| {
            Brace::List(vec![
                Brace::atom(&item.header.uuid),
                Brace::atom(item.first_document()),
            ])
        }));
        relations.extend(journals.iter().map(|item| {
            Brace::List(vec![
                Brace::atom(&item.header.uuid),
                Brace::atom(item.first_document()),
            ])
        }));
        service.insert(CACHE_59274B8D, serialize_row(&Brace::List(relations)));
    }
    super::nonpersistent::append_type_index(nonpersistent, &all, &mut sections)?;
    sections.extend(enum_section);
    super::constants::append_caches(constants, &all, &mut sections, &mut sets, &mut synonyms)?;
    sections.extend(exchange_section);
    let exchange_sections = exchange_plans
        .iter()
        .flat_map(|item| item.facts.sections.iter())
        .collect::<Vec<_>>();
    if !exchange_sections.is_empty() {
        let order = iteration_order(
            exchange_sections
                .iter()
                .map(|section| section.uuid.as_str()),
        )?;
        sections.push(Section {
            class: tabular_class(super::exchange_plans::KIND)
                .context("exchange plan tabular class missing")?
                .to_owned(),
            entries: order
                .into_iter()
                .map(|uuid| {
                    section_entry(
                        exchange_sections
                            .iter()
                            .find(|section| section.uuid == uuid)
                            .expect("input exchange section"),
                    )
                })
                .collect(),
        });
    }
    for enumeration in enumerations {
        let facts = &enumeration.facts;
        sets.add_object(
            &facts.kind,
            &enum_type_slots(facts)?
                .into_iter()
                .map(|slot| (slot.index, slot.type_id))
                .collect::<Vec<_>>(),
        )?;
        help.entries.push(HelpProps::enum_entry(facts)?);
        for property in [
            "ListPresentation",
            "ExtendedListPresentation",
            "Explanation",
        ] {
            let pairs = facts.localized(property)?;
            if !pairs.is_empty() {
                synonyms.add_initial_object(property, &facts.uuid, &pairs, &all, &kind_of_class)?;
            }
        }
    }
    if !filter_owners.is_empty() {
        super::filter_criteria::append(
            filter_owners,
            &filter_content,
            &all,
            &mut sections,
            &mut table_names,
            &mut synonyms,
            service,
        )?;
        service.insert(rows::NAMES_TABLES, table_names.render());
    }
    if !calculation_charts.is_empty() || !calculation_registers.is_empty() {
        for chart in calculation_charts {
            chart.append_names(&running.names_after, &mut table_names)?;
        }
        for register in calculation_registers {
            register.append_names(&running.names_after, &mut table_names)?;
        }
        service.insert(rows::NAMES_TABLES, table_names.render());
    }
    super::generated_types::append(generated_owners, &all, &mut sections, &mut sets)?;
    super::nested_external_sources::append_types(external_graphs, &mut sections)?;
    super::nested_external_sources::append_names_help(
        external_graphs,
        &running.names_after,
        &mut table_names,
        &mut help,
    )?;
    service.insert(rows::NAMES_TABLES, table_names.render());
    super::calculation_families::append_caches(
        calculation_charts,
        calculation_registers,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
        &mut help,
    )?;
    let index = ordered_type_index(sections)?;
    // Native inserts global type-pattern properties after the metadata walk.
    help.entries.extend(global_help);
    let help_order = iteration_order(help.entries.iter().map(|entry| entry.key.as_str()))?;
    let help = HelpProps {
        entries: help_order
            .into_iter()
            .map(|key| {
                help.entries
                    .iter()
                    .find(|entry| entry.key == key)
                    .expect("input property")
                    .clone()
            })
            .collect(),
    };
    service.insert(rows::TYPE_INDEX, index.render());
    let mut register_owners: Vec<_> = information_registers
        .iter()
        .map(|register| register.recorder_owner(&created))
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();
    for register in accumulation_registers {
        register_owners.push(register.recorder_owner(&created)?);
    }
    for register in calculation_registers {
        register_owners.push(register.recorder_owner(&created)?);
    }
    for register in accounting_registers {
        register_owners.push(register.recorder_owner(&created)?);
    }
    let recorder_order = created
        .iter()
        .filter(|doc| doc.kind == ObjectKind::Document)
        .map(|doc| doc.uuid.clone())
        .collect::<Vec<_>>();
    service.insert(
        rows::OWNER_MAP,
        OwnerMap::initial_relations(register_owners, owner_entries, &recorder_order)?.render(),
    );
    service.insert(rows::TYPE_SETS, sets.render());
    service.insert(rows::HELP_PROPS, help.render());
    service.insert(rows::SYNONYMS, synonyms.render());
    let enum_names = enumerations
        .iter()
        .map(|item| {
            item.values
                .iter()
                .map(|value| value.name.clone())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let enum_types = enumerations
        .iter()
        .zip(&enum_names)
        .map(|(item, values)| InitialEnumeration {
            name: &item.facts.name,
            values,
        })
        .collect::<Vec<_>>();
    let deferred = calculation_charts
        .iter()
        .map(|chart| chart.xdto(&context.common, &refs, calculation_charts.len() == 1))
        .collect::<Result<Vec<_>>>()?;
    let mut accounting_blocks = Vec::new();
    for register in accounting_registers {
        accounting_blocks.extend(register.xdto(account_charts, &created, &refs, &common)?);
    }
    let mut model = XdtoModel::initial_objects_with_family_phases(
        &xdto,
        &enum_types,
        &deferred,
        &accounting_blocks,
    )?;
    super::nested_external_sources::append_xdto(external_graphs, &mut model)?;
    for register in information_registers {
        register.append_xdto(&created, &context.refs, &refs, &context.common, &mut model)?;
    }
    for register in accumulation_registers {
        register.append_xdto(&created, &context.refs, &refs, &context.common, &mut model)?;
    }
    for sequence in sequences {
        sequence.append_xdto(&context.refs, &refs, &context.common, &mut model)?;
    }
    super::constants::append_xdto(constants, &context.refs, &refs, &mut model)?;
    for chart in &deferred {
        model.append_deferred_initial_object(chart)?;
    }
    for register in calculation_registers {
        register.append_xdto(
            calculation_charts,
            &created,
            &context.common,
            &refs,
            &mut model,
        )?;
    }
    service.insert(rows::XDTO, model.render());
    Ok(PhysicalBootstrap {
        schema,
        names: running.names_after,
        tables,
        initial_rows,
    })
}

fn ordered_type_index(sections: Vec<Section>) -> Result<TypeIndex> {
    let insertion = initial_cache_phases::TYPE_INDEX_CLASS_ORDER
        .iter()
        .copied()
        .filter(|class| sections.iter().any(|section| section.class == *class))
        .collect::<Vec<_>>();
    ensure!(
        insertion.len() == sections.len(),
        "unrepresented or duplicate initial type index class"
    );
    let section_order = iteration_order(insertion)?;
    let mut ordered = Vec::new();
    ordered.try_reserve(section_order.len())?;
    for class in section_order {
        ordered.push(
            sections
                .iter()
                .find(|section| section.class == class)
                .context("missing initial type index section")?
                .clone(),
        );
    }
    Ok(TypeIndex { sections: ordered })
}

fn allocate_constants_name(running: &mut Running) -> Result<()> {
    running.allocate(NIL_UUID, CONSTANTS_GROUP_KIND)?;
    Ok(())
}
