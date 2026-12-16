//! Initial tables and caches, built from the complete staged metadata traversal.

use crate::metadata_model::brace::{Brace, NIL_UUID};
use crate::restructure::caches::{
    facts::tabular_class,
    help_props::{Entry as HelpEntry, HelpProps},
    members::{SectionMember, catalog_attribute_nullable},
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
    entry::RefTables,
    names::DbNames,
    object::ObjectKind,
    plan::{Inputs, Running, StagedImage},
    schema::{DbSchema, PhysicalTable},
};
use anyhow::{Context as _, Result, ensure};
use ibcmd_restructure::schema::common_attribute_layout::DOCUMENT_INDEX_KIND;
use ibcmd_restructure::service_cache::{
    CONSTANT_TABLE_KIND, CONSTANT_VALUE_KIND, CONSTANTS_GROUP_KIND, WebSocketClientLayout,
};
use std::collections::BTreeMap;

use super::{
    accumulation_registers, constants, exchange_plan, external_sources, generated_types,
    information_registers, nested_external_sources, type_dependencies::Dependencies,
};

pub(super) struct PhysicalBootstrap {
    pub schema: DbSchema,
    pub names: DbNames,
    pub tables: Vec<PhysicalTable>,
    pub initial_rows: Vec<ibcmd_restructure::initial::InitialTableRows>,
}

pub(super) fn allocate_shared_fields(
    owner: &str,
    running: &mut Running,
    common: &CommonAttributes,
) -> Result<()> {
    for attribute in common.applying(owner) {
        if running
            .names_after
            .number_of(&attribute.uuid, "Fld")
            .is_none()
        {
            running.allocate(&attribute.uuid, "Fld")?;
        }
    }
    Ok(())
}

pub(super) fn section_allocation_count(sections: &[SectionMember]) -> Option<usize> {
    sections.iter().try_fold(0usize, |count, section| {
        count.checked_add(2)?.checked_add(section.attributes.len())
    })
}

pub(super) fn allocate_sections(running: &mut Running, sections: &[SectionMember]) -> Result<()> {
    for section in sections {
        running.allocate(&section.uuid, "VT")?;
        running.allocate(
            &section.uuid,
            ibcmd_restructure::names::LINE_NUMBER_FIELD_KIND,
        )?;
        for attribute in &section.attributes {
            running.allocate(&attribute.uuid, "Fld")?;
        }
    }
    Ok(())
}

pub(super) fn append_section_xdto(
    family: Family,
    owner: &str,
    sections: &[SectionMember],
    refs: &RefNames,
    attribute_lines: &mut Vec<String>,
) -> Result<Vec<String>> {
    let mut section_blocks = Vec::new();
    for section in sections {
        attribute_lines.push(section_property_line(
            family,
            owner,
            &section.name,
            section.line_number_length,
        ));
        let lines = section
            .attributes
            .iter()
            .map(|attribute| attribute_property(&attribute.name, &attribute.pattern, false, refs))
            .collect::<Result<Vec<_>>>()?;
        section_blocks.push(section_row_block(family, owner, &section.name, &lines));
    }
    Ok(section_blocks)
}

pub(super) struct PhysicalInput<'a, 'b> {
    pub staged: &'a BTreeMap<String, &'b Vec<u8>>,
    pub root: &'a Brace,
    pub root_row: &'a [u8],
    pub enumerations: &'a [super::enumerations::Enumeration],
    pub exchange_plans: &'a [exchange_plan::ExchangePlan],
    pub exchange_seed: Option<exchange_plan::Seed>,
    pub scheduled_jobs: &'a [super::scheduled_jobs::Job],
    pub publication_identity: uuid::Uuid,
    pub constants: &'a [super::constants::Constant],
    pub functional_options: &'a [super::functional_options::FunctionalOption],
    pub configuration_uuid: &'a str,
    pub legacy_catalog: bool,
    pub spreadsheet_help: Vec<String>,
    pub information_registers: &'a [information_registers::InformationRegister],
    pub accumulation_registers: &'a [accumulation_registers::AccumulationRegister],
    pub account_charts: &'a [super::account_charts::AccountChart],
    pub legacy_account_rowversion: Option<ibcmd_restructure::initial::InitialValue>,
    pub calculation_registers: &'a [super::calculation_registers::Register],
    pub accounting_registers: &'a [super::accounting_registers::AccountingRegister],
    pub filters: &'a [super::filter_criteria::Filter],
    pub sequences: &'a [super::sequences::Sequence],
    pub journals: &'a [super::document_journals::Journal],
    pub characteristic_charts: &'a [super::characteristic_charts::Chart],
    pub calculation_charts: &'a [super::calculation_charts::Chart],
    pub business_task: &'a [super::business_task::Owner],
    pub plain_owners: &'a [super::nonpersistent::Owner],
    pub common_forms: &'a [ibcmd_metadata_model::metadata_model::common::CommonFormServiceFacts],
    pub owned_forms: &'a super::owned_forms::InitialOwnedForms,
    pub physical_commands: &'a super::command_groups::PhysicalCommands,
    pub owned_form_help: Vec<crate::restructure::caches::help_props::Entry>,
    pub command_group_help: &'a [HelpEntry],
    pub external_owners: &'a [external_sources::Owner],
    pub external_graphs: &'a [nested_external_sources::Graph],
    pub subsystem_help: &'a [HelpEntry],
    pub subsystem_explanations: &'a [(String, Vec<(String, String)>)],
}

pub(super) fn build(
    input: PhysicalInput<'_, '_>,
    mut names: DbNames,
    mut schema: DbSchema,
    service: &mut BTreeMap<&'static str, Vec<u8>>,
    generated_owners: Vec<generated_types::Generated>,
) -> Result<PhysicalBootstrap> {
    let PhysicalInput {
        staged,
        root,
        root_row,
        enumerations,
        exchange_plans,
        exchange_seed,
        scheduled_jobs,
        publication_identity,
        constants,
        functional_options,
        configuration_uuid,
        legacy_catalog,
        spreadsheet_help,
        information_registers,
        accumulation_registers,
        account_charts,
        legacy_account_rowversion,
        calculation_registers,
        accounting_registers,
        filters,
        sequences,
        journals,
        characteristic_charts,
        calculation_charts,
        business_task,
        command_group_help,
        plain_owners,
        common_forms,
        owned_forms,
        physical_commands,
        owned_form_help,
        external_owners,
        external_graphs,
        subsystem_help,
        subsystem_explanations,
    } = input;
    let has_external_parameters = !external_owners.is_empty();
    let external_allocations = external_graphs.iter().try_fold(0usize, |count, graph| {
        count
            .checked_add(graph.allocation_count())
            .context("external-source virtual allocation count overflow")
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
    let service_tables = super::service_tables::Tables::collect(&all)?;
    let plain_help = super::nonpersistent::help(plain_owners)?;
    let form_help = common_forms
        .iter()
        .map(|form| HelpProps::common_form_entry(&form.header.uuid, form.form_type));
    let common_order = all
        .iter()
        .find(|collection| collection.class == COMMON_ATTRIBUTE_CLASS)
        .map(|collection| collection.objects.as_slice())
        .unwrap_or_default();
    let common = CommonAttributes::descriptors_from_rows(common_order, &|id| {
        image.new_descriptors.get(id).and_then(|row| {
            let bytes = ibcmd_restructure::configuration_service::inflate_complete_row(row).ok()?;
            crate::metadata_model::brace::parse_row_strict(&bytes).ok()
        })
    })?;
    for attribute in &common.attributes {
        ensure!(
            !attribute.separates_data
                && attribute
                    .content
                    .keys()
                    .all(|id| created.iter().any(|owner| owner.uuid == *id)
                        || information_registers
                            .iter()
                            .any(|owner| owner.header.uuid == *id)
                        || accumulation_registers
                            .iter()
                            .any(|owner| owner.header.uuid == *id)
                        || journals.iter().any(|owner| owner.header.uuid == *id)
                        || sequences.iter().any(|owner| owner.header.uuid == *id)
                        || calculation_charts
                            .iter()
                            .any(|chart| chart.facts.uuid == *id)
                        || characteristic_charts
                            .iter()
                            .any(|chart| chart.facts.uuid == *id)
                        || calculation_registers.iter().any(|r| r.header.uuid == *id)
                        || accounting_registers.iter().any(|r| r.header.uuid == *id)
                        || exchange_plans.iter().any(|node| node.facts.uuid == *id)
                        || account_charts.iter().any(|chart| chart.facts.uuid == *id)
                        || business_task.iter().any(|owner| owner.header.uuid == *id)),
            "initial common attribute use map has an unrepresented owner or data-separation effect"
        );
        ensure!(
            (0..=2).contains(&attribute.indexing),
            "unknown common attribute indexing"
        );
    }
    for sequence in sequences {
        sequence.bind(&created)?;
    }
    for journal in journals {
        journal.bind(&created)?;
    }
    for register in calculation_registers {
        register.bind(calculation_charts, &created, &common)?;
    }
    for register in accounting_registers {
        register.bind(account_charts, &created, &common)?;
    }
    for chart in account_charts {
        chart.bind(&common)?;
    }
    for chart in characteristic_charts {
        chart.bind(&common)?;
    }
    for chart in calculation_charts {
        chart.bind(&common)?;
    }
    super::business_task::bind(business_task, &common)?;
    if created.is_empty()
        && business_task.is_empty()
        && enumerations.is_empty()
        && exchange_plans.is_empty()
        && constants.is_empty()
        && information_registers.is_empty()
        && accumulation_registers.is_empty()
        && account_charts.is_empty()
        && calculation_registers.is_empty()
        && accounting_registers.is_empty()
        && sequences.is_empty()
        && journals.is_empty()
        && characteristic_charts.is_empty()
        && calculation_charts.is_empty()
    {
        ensure!(
            functional_options.is_empty(),
            "functional option location has no represented physical store"
        );
        let other_allocations =
            !generated_owners.is_empty() || has_external_parameters || !filters.is_empty();
        if has_external_parameters
            || !filters.is_empty()
            || service_tables.count() != 0
            || all.iter().any(|family| {
                kind_of_class(&family.class) == Some(WebSocketClientLayout::KIND)
                    && WebSocketClientLayout::reserves_initial_constants_group(family.objects.len())
            })
            || generated_owners
                .iter()
                .any(generated_types::Generated::reserves_constants)
            || !scheduled_jobs.is_empty()
        {
            let next = names
                .max
                .checked_add(1)
                .context("DBNames counter exhausted")?;
            next.checked_add(1 + u64::from(has_external_parameters))
                .and_then(|end| end.checked_add(u64::try_from(external_allocations).ok()?))
                .and_then(|end| end.checked_add(u64::try_from(service_tables.count()).ok()?))
                .and_then(|end| end.checked_add(u64::try_from(scheduled_jobs.len()).ok()?))
                .filter(|end| *end <= i64::MAX as u64)
                .context("initial DBNames counter overflow")?;
            let mut running = Running {
                next,
                names_after: names,
            };
            nested_external_sources::allocate_in_owner_order(external_graphs, &mut running)?;
            if has_external_parameters {
                external_sources::allocate_parameters(&mut running)?;
            }
            service_tables.allocate(&mut running)?;
            for job in scheduled_jobs {
                running.allocate(&job.uuid, super::scheduled_jobs::TABLE_KIND)?;
            }
            allocate_constants_name(&mut running)?;
            names = running.names_after;
        }
        let type_dependencies =
            Dependencies::build(&[], &[], &generated_owners, &[], &[], plain_owners, &[])?;
        if other_allocations || !plain_owners.is_empty() {
            for owner in &generated_owners {
                owner.validate_direct_domain(&RefTables::default())?;
            }
            let mut sections = Vec::new();
            let mut sets = TypeSets::parse(&service[rows::TYPE_SETS])?;
            super::nonpersistent::append_type_index(plain_owners, &all, &mut sections)?;
            if !filters.is_empty() {
                let mut table_names = NamesTables::parse(&service[rows::NAMES_TABLES])?;
                let mut synonyms = Synonyms::parse(&service[rows::SYNONYMS])?;
                super::filter_criteria::append(
                    filters,
                    &all,
                    &mut sections,
                    &mut table_names,
                    &mut synonyms,
                    service,
                )?;
                service.insert(rows::NAMES_TABLES, table_names.render());
                service.insert(rows::SYNONYMS, synonyms.render());
            }
            generated_types::append(generated_owners, &all, &mut sections, &mut sets)?;
            external_sources::append_index(external_owners, &all, &mut sections)?;
            nested_external_sources::append_types(external_graphs, &mut sections)?;
            service.insert(rows::TYPE_INDEX, ordered_type_index(sections)?.render());
            service.insert(rows::TYPE_SETS, sets.render());
        }
        if !plain_owners.is_empty()
            || !common_forms.is_empty()
            || !subsystem_help.is_empty()
            || !command_group_help.is_empty()
        {
            let mut help = Vec::with_capacity(
                subsystem_help.len() + command_group_help.len() + common_forms.len() + 1,
            );
            help.extend(plain_help);
            help.extend(form_help);
            help.extend_from_slice(subsystem_help);
            help.extend_from_slice(command_group_help);
            let [global] =
                <[_; 1]>::try_from(HelpProps::parse(&service[rows::HELP_PROPS])?.entries)
                    .map_err(|_| anyhow::anyhow!("unrepresented initial global property seed"))?;
            type_dependencies.append(&mut help, global)?;
            service.insert(rows::HELP_PROPS, ordered_help(help)?.render());
        }
        if !plain_owners.is_empty()
            || !common_forms.is_empty()
            || !subsystem_explanations.is_empty()
        {
            let mut synonyms = Synonyms::parse(&service[rows::SYNONYMS])?;
            super::nonpersistent::presentations(plain_owners, &mut synonyms, &all)?;
            super::forms::add_presentations(common_forms, &mut synonyms, &all)?;
            if !subsystem_explanations.is_empty() {
                synonyms.prepend_initial_explanations(
                    subsystem_explanations,
                    &all,
                    &kind_of_class,
                )?;
            }
            service.insert(rows::SYNONYMS, synonyms.render());
        }
        let mut tables = Vec::new();
        nested_external_sources::append_no_physical(external_graphs, &names, service)?;
        if has_external_parameters {
            external_sources::append_parameters(&names, &mut schema, &mut tables)?;
        }
        service_tables.append(&names, &mut schema, &mut tables)?;
        let mut initial_rows = Vec::new();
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
        owned_forms.account_for_physical(&item.uuid, &mut item.members)?;
        physical_commands.account_for_physical(
            &item.facts.kind,
            &item.uuid,
            &item.row,
            &mut item.members,
        )?;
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
    information_registers::bind_recorders(
        information_registers,
        accumulation_registers,
        accounting_registers,
        calculation_registers,
        &created,
    )?;
    for register in information_registers {
        register.bind_common(&common)?;
    }
    for register in accumulation_registers {
        register.bind_common(&common)?;
    }
    let type_dependencies = Dependencies::build(
        &created,
        constants,
        &generated_owners,
        information_registers,
        accumulation_registers,
        plain_owners,
        business_task,
    )?;
    let register_allocations = information_registers
        .iter()
        .try_fold(0usize, |sum, register| {
            sum.checked_add(register.allocation_count()?)
        })
        .context("initial information register allocation overflow")?;
    let accumulation_allocations = accumulation_registers
        .iter()
        .try_fold(
            usize::from(
                accumulation_registers
                    .iter()
                    .any(|register| register.turnover()),
            ),
            |sum, register| sum.checked_add(register.allocation_count()?),
        )
        .context("initial accumulation register allocation overflow")?;
    let common_allocations = common
        .attributes
        .iter()
        .try_fold(0usize, |count, attribute| {
            let exchange_field = exchange_plans
                .iter()
                .any(|node| attribute.applies_to(&node.facts.uuid));
            let field = exchange_field
                || business_task
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || created
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.uuid))
                || information_registers
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || accumulation_registers
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || journals
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || sequences
                    .iter()
                    .any(|owner| attribute.applies_to(&owner.header.uuid))
                || calculation_charts
                    .iter()
                    .any(|chart| attribute.applies_to(&chart.facts.uuid))
                || characteristic_charts
                    .iter()
                    .any(|chart| attribute.applies_to(&chart.facts.uuid))
                || calculation_registers
                    .iter()
                    .any(|r| attribute.applies_to(&r.header.uuid))
                || accounting_registers
                    .iter()
                    .any(|r| attribute.applies_to(&r.header.uuid))
                || account_charts
                    .iter()
                    .any(|chart| attribute.applies_to(&chart.facts.uuid));
            let document_index = attribute.indexing != 0
                && (exchange_field
                    || created.iter().any(|owner| {
                        owner.kind == ObjectKind::Document && attribute.applies_to(&owner.uuid)
                    })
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
                .checked_add(usize::from(document_index))?
                .checked_add(usize::from(sequence_index))?
                .checked_add(usize::from(accumulation_index))
        })
        .context("initial common attribute allocation overflow")?;
    let business_allocations = business_task
        .iter()
        .try_fold(0usize, |count, owner| {
            count.checked_add(owner.allocation_count()?)
        })
        .context("initial process/task allocation overflow")?;
    let distributed = exchange_plans.iter().any(|plan| plan.distributed);
    let allocation_count = created
        .iter()
        .try_fold(1usize, |count, item| {
            let own = item.members.attributes.len();
            count
                .checked_add(1)?
                .checked_add(own)?
                .checked_add(section_allocation_count(&item.members.sections)?)?
                .checked_add(usize::from(item.kind == ObjectKind::Catalog))
        })
        .and_then(|count| count.checked_add(enumerations.len()))
        .and_then(|count| count.checked_add(exchange_plans.len()))
        .and_then(|count| count.checked_add(usize::from(distributed)))
        .and_then(|count| count.checked_add(constants.len().checked_mul(2)?))
        .and_then(|count| count.checked_add(register_allocations))
        .and_then(|count| count.checked_add(accumulation_allocations))
        .and_then(|count| {
            calculation_charts.iter().try_fold(count, |n, chart| {
                n.checked_add(chart.allocation_count())?.checked_add(1)
            })
        })
        .and_then(|count| count.checked_add(characteristic_charts.len().checked_mul(2)?))
        .and_then(|count| {
            sequences.iter().try_fold(count, |n, owner| {
                n.checked_add(2)?.checked_add(owner.dimensions.len())
            })
        })
        .and_then(|count| count.checked_add(journals.len()))
        .and_then(|count| count.checked_add(account_charts.len().checked_mul(2)?))
        .and_then(|count| {
            accounting_registers.iter().try_fold(count, |n, register| {
                n.checked_add(register.allocation_count())
            })
        })
        .and_then(|count| count.checked_add(calculation_registers.len()))
        .and_then(|count| count.checked_add(common_allocations))
        .and_then(|count| count.checked_add(business_allocations))
        .and_then(|count| count.checked_add(usize::from(has_external_parameters)))
        .and_then(|count| count.checked_add(external_allocations))
        .and_then(|count| count.checked_add(service_tables.count()))
        .and_then(|count| count.checked_add(scheduled_jobs.len()))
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
    nested_external_sources::allocate_in_owner_order(external_graphs, &mut running)?;
    // First application allocates all main tables before each owner's
    // attributes and sections. Incremental creation has a different order.
    for exchange in exchange_plans {
        running.allocate(&exchange.facts.uuid, exchange_plan::TABLE_KIND)?;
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
    // Measured initial global relation allocation occurs between catalog
    // and document member allocations.
    let mut pending_external_parameters = has_external_parameters;
    for item in &created {
        if pending_external_parameters && item.kind == ObjectKind::Document {
            external_sources::allocate_parameters(&mut running)?;
            pending_external_parameters = false;
        }
        for attribute in &item.members.attributes {
            running.allocate(&attribute.uuid, "Fld")?;
        }
        allocate_shared_fields(&item.uuid, &mut running, &common)?;
        allocate_sections(&mut running, &item.members.sections)?;
        if item.kind == ObjectKind::Document {
            for attribute in common.applying(&item.uuid) {
                if attribute.indexing != 0
                    && running
                        .names_after
                        .number_of(&attribute.uuid, DOCUMENT_INDEX_KIND)
                        .is_none()
                {
                    running.allocate(&attribute.uuid, DOCUMENT_INDEX_KIND)?;
                }
            }
        }
    }
    if pending_external_parameters {
        external_sources::allocate_parameters(&mut running)?;
    }
    for journal in journals {
        journal.allocate(&mut running, &common)?;
    }
    service_tables.allocate(&mut running)?;
    for chart in calculation_charts {
        allocate_shared_fields(&chart.facts.uuid, &mut running, &common)?;
        chart.allocate_displacement(&mut running)?;
    }
    for register in calculation_registers {
        register.allocate(&mut running)?;
    }
    for chart in account_charts {
        allocate_shared_fields(&chart.facts.uuid, &mut running, &common)?;
    }
    for register in accounting_registers {
        register.allocate(&mut running, &common)?;
    }
    for register in accounting_registers {
        register.allocate_option(&mut running)?;
    }
    for plan in exchange_plans {
        allocate_shared_fields(&plan.facts.uuid, &mut running, &common)?;
        for attribute in common.applying(&plan.facts.uuid) {
            if attribute.indexing != 0
                && running
                    .names_after
                    .number_of(&attribute.uuid, DOCUMENT_INDEX_KIND)
                    .is_none()
            {
                running.allocate(&attribute.uuid, DOCUMENT_INDEX_KIND)?;
            }
        }
    }
    let registration = distributed
        .then(|| running.allocate(NIL_UUID, exchange_plan::DISTRIBUTED_REGISTER_KIND))
        .transpose()?;
    for item in constants {
        running.allocate(&item.uuid, CONSTANT_TABLE_KIND)?;
        running.allocate(&item.uuid, CONSTANT_VALUE_KIND)?;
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
        allocate_shared_fields(&chart.facts.uuid, &mut running, &common)?;
    }
    for owner in business_task {
        owner.allocate_members(&mut running, &common)?;
    }
    for chart in account_charts {
        if schema.generation().is_some() && chart.has_predefined() {
            running.allocate(
                &chart.facts.uuid,
                ibcmd_restructure::schema::account_chart_layout::STATE_KIND,
            )?;
        }
    }
    for item in &created {
        if item.kind == ObjectKind::Catalog {
            running.reserve();
        }
    }
    // Calculation chart reservations precede scheduled jobs and Consts.
    for _ in calculation_charts {
        running.reserve();
    }
    for job in scheduled_jobs {
        running.allocate(&job.uuid, super::scheduled_jobs::TABLE_KIND)?;
    }
    // A first physical metadata traversal reserves the constants singleton name,
    // even with an empty Constants collection (four independent native probes).
    allocate_constants_name(&mut running)?;
    let mut table_names = NamesTables::parse(&service[rows::NAMES_TABLES])?;
    for chart in characteristic_charts {
        chart.allocate_state(&mut running)?;
        chart.append_names(&running.names_after, &mut table_names)?;
    }
    // Account charts also reserve a number after Consts, without a DBNames entry.
    for chart in account_charts {
        if schema.generation().is_none() || !chart.has_predefined() {
            running.reserve();
        }
        chart.append_names(&running.names_after, &mut table_names)?;
    }
    for register in accounting_registers {
        register.append_names(&running.names_after, &mut table_names)?;
    }
    for owner in business_task {
        owner.append_names(&running.names_after, &mut table_names)?;
    }
    let node_number = |exchange: &exchange_plan::ExchangePlan| {
        running
            .names_after
            .number_of(&exchange.facts.uuid, exchange_plan::TABLE_KIND)
            .context("initial ExchangePlan has no Node number")
    };
    for exchange in exchange_plans {
        let table_number = node_number(exchange)?;
        let facts = &exchange.facts;
        table_names.entries.push(
            NewTable {
                kind: &facts.kind,
                name: &facts.name,
                object: &facts.uuid,
                table_number,
                ref_type_id: &facts.generated_type("Ref")?.type_id,
                predecessor: None,
                successor: None,
            }
            .entry()?,
        );
    }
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
    for sequence in sequences {
        sequence.append_names(&running.names_after, &mut table_names)?;
    }
    for chart in calculation_charts {
        chart.append_names(&running.names_after, &mut table_names)?;
    }
    for register in calculation_registers {
        register.append_names(&running.names_after, &mut table_names)?;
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
    constants::append_names(
        constants,
        &running.names_after,
        configuration_uuid,
        &mut table_names,
    )?;
    let mut external_help = HelpProps {
        entries: Vec::new(),
    };
    nested_external_sources::append_names_help(
        external_graphs,
        &running.names_after,
        &mut table_names,
        &mut external_help,
    )?;
    if schema.generation().is_some() {
        table_names.entries.sort_by_key(|entry| {
            account_charts
                .iter()
                .any(|chart| chart.facts.uuid == entry.object)
        });
    }
    service.insert(rows::NAMES_TABLES, table_names.render());
    // Validate every definition even when it has no consumer. Reference-only
    // tables deliberately contain no alias graph, so an initial nested alias
    // cannot silently become a valid domain by being expanded here.
    if !generated_owners.is_empty() {
        let reference_tables = RefTables::build(&table_names);
        for owner in &generated_owners {
            owner.validate_direct_domain(&reference_tables)?;
        }
    }
    let inputs = Inputs {
        root_row: root_row.to_vec(),
        staged: image,
        cache_rows: vec![(rows::NAMES_TABLES.to_owned(), table_names.render())],
        ..Default::default()
    };
    let context = create::initial_context(&inputs)?;
    for sequence in sequences {
        sequence.validate_mapped_types(&created, &context.refs)?;
    }
    for option in functional_options {
        option.validate_location(constants, information_registers, &context.refs)?;
    }
    let mut tables = vec![];
    let mut pending_external_parameters = has_external_parameters;
    for item in &created {
        if pending_external_parameters && item.kind == ObjectKind::Document {
            external_sources::append_parameters(&running.names_after, &mut schema, &mut tables)?;
            pending_external_parameters = false;
        }
        let (object, mut entry) =
            create::plan_initial_created(&running, &schema, &context, item, legacy_catalog)?;
        super::additional_indexes::append(staged, &running.names_after, item, &mut entry)?;
        schema.insert_rebuilt(entry);
        tables.extend(object.tables.into_iter().map(|table| table.table));
    }
    if pending_external_parameters {
        external_sources::append_parameters(&running.names_after, &mut schema, &mut tables)?;
    }
    for journal in journals {
        journal.append_tables(
            &running.names_after,
            &context,
            &created,
            &mut schema,
            &mut tables,
        )?;
    }
    service_tables.append(&running.names_after, &mut schema, &mut tables)?;
    for chart in calculation_charts {
        chart.append_tables(
            &running.names_after,
            &context.refs,
            &context.common,
            &mut schema,
            &mut tables,
        )?;
    }
    let mut initial_rows = Vec::new();
    for chart in account_charts {
        let start = tables.len();
        chart.append_tables(
            &running.names_after,
            &context.refs,
            &context.common,
            &mut schema,
            &mut tables,
        )?;
        let [table] = &tables[start..] else {
            anyhow::bail!("unexpected account chart relation count")
        };
        if let Some(row) = chart.initial_row(table, legacy_account_rowversion.as_ref())? {
            initial_rows.push(row);
        }
        if schema.generation().is_some() && chart.has_predefined() {
            let number = running
                .names_after
                .number_of(
                    &chart.facts.uuid,
                    ibcmd_restructure::schema::account_chart_layout::STATE_KIND,
                )
                .context("missing account state relation")?;
            let entry = ibcmd_restructure::schema::account_state_entry(number)?;
            tables.extend(ibcmd_restructure::schema::physical_tables(
                &ibcmd_restructure::schema::TableView::new(&entry)?,
            )?);
            schema.append_initial(entry)?;
        }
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
        let seed = exchange_seed.context("initial ExchangePlan requires a backend clock")?;
        let generated = exchange.initial_node(
            node_number(exchange)?,
            publication_identity,
            seed,
            &running.names_after,
            &context.common,
        )?;
        schema.append_initial(generated.schema_entry)?;
        tables.push(generated.records.definition().clone());
        initial_rows.push(generated.records);
    }
    if let Some(number) = registration {
        let entry = ibcmd_restructure::schema::configuration_change_entry(number)?;
        tables.extend(ibcmd_restructure::schema::physical_tables(
            &ibcmd_restructure::schema::TableView::new(&entry)?,
        )?);
        schema.append_initial(entry)?;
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
    for enumeration in enumerations {
        let number = running
            .names_after
            .number_of(&enumeration.facts.uuid, &enumeration.facts.kind)
            .context("initial enum has no table number")?;
        let ids = enumeration
            .values
            .iter()
            .map(|value| Ok(*super::wire_uuid(&value.uuid)?.as_bytes()))
            .collect::<Result<Vec<_>>>()?;
        let generated = ibcmd_restructure::initial::enumeration(number, &ids)?;
        schema.insert_rebuilt(generated.schema_entry);
        tables.push(generated.records.definition().clone());
        initial_rows.push(generated.records);
    }
    constants::append_tables(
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
        first_turnover &= !register.turnover();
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
        let start = tables.len();
        chart.append_tables(
            &running.names_after,
            &context.refs,
            &context.common,
            &mut schema,
            &mut tables,
        )?;
        let [table] = &tables[start..] else {
            anyhow::bail!("unexpected characteristic chart relation count");
        };
        if let Some(rows) = chart.initial_rows(table, publication_identity)? {
            initial_rows.push(rows);
            initial_rows.push(chart.append_state(
                &running.names_after,
                &mut schema,
                &mut tables,
            )?);
        }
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
    let refs = RefNames::build(&table_names).with_defined_types(&context.refs);
    for chart in account_charts {
        xdto.push(chart.xdto(&context.common, &refs)?);
    }
    super::account_charts::append_caches(
        account_charts,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
        &mut help,
    )?;
    super::characteristic_charts::append_caches(
        characteristic_charts,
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
    super::calculation_charts::append_caches(
        calculation_charts,
        calculation_registers,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
        &mut help,
    )?;
    for owner in business_task {
        xdto.push(owner.xdto(business_task, &refs, &context.common)?);
    }
    let mut exchange_types = BTreeMap::new();
    let mut exchange_help = Vec::new();
    for exchange in exchange_plans {
        let facts = &exchange.facts;
        let types = reference_type_slots(facts)?;
        sets.add_object(
            exchange_plan::KIND,
            &types
                .iter()
                .map(|slot| (slot.index, slot.type_id.clone()))
                .collect::<Vec<_>>(),
        )?;
        exchange_types.insert(facts.uuid.as_str(), types);
        exchange_help.push(HelpProps::exchange_plan_entry(facts)?);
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
        let standard_lines = exchange_plan_standard_properties(&facts.name);
        let mut occupied = std::collections::BTreeSet::new();
        let mut attribute_lines = Vec::new();
        for attribute in context.common.applying(&facts.uuid) {
            let name = attribute.name.to_lowercase();
            let token = format!(" name=\"{}\"", ibcmd_1c_text::escape_xml_text(&name));
            ensure!(
                occupied.insert(name)
                    && !standard_lines
                        .iter()
                        .any(|line| line.to_lowercase().contains(&token)),
                "duplicate shared XDTO property in {}",
                facts.name
            );
            attribute_lines.push(attribute_property(
                &attribute.name,
                &attribute.pattern,
                false,
                &refs,
            )?);
        }
        xdto.push(InitialObject {
            family: Family::ExchangePlan,
            name: &facts.name,
            standard_lines,
            attribute_lines,
            section_blocks: Vec::new(),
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
        append_section_types(kind, items.iter().map(|item| &item.facts), &mut sections)?;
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
                    // The complete initial root orders Explanation alongside the
                    // other localized sections. Incremental writes lack that census.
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
                help.entries.push(HelpProps::initial_catalog_entry(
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
            // Shared properties join this owner's exact XDTO namespace,
            // not its tabular-section row namespace.
            let mut occupied = item
                .members
                .attributes
                .iter()
                .map(|attribute| attribute.name.to_lowercase())
                .chain(
                    item.members
                        .sections
                        .iter()
                        .map(|section| section.name.to_lowercase()),
                )
                .collect::<std::collections::BTreeSet<_>>();
            for attribute in context.common.applying(&item.uuid) {
                let name = attribute.name.to_lowercase();
                // standard_lines come only from the typed standard-property
                // writers above (no source XML parsing or heuristic).
                let token = format!(" name=\"{}\"", ibcmd_1c_text::escape_xml_text(&name));
                ensure!(
                    occupied.insert(name)
                        && !standard_lines
                            .iter()
                            .any(|line| line.to_lowercase().contains(&token)),
                    "duplicate shared XDTO property in {}",
                    facts.name
                );
                attribute_lines.push(attribute_property(
                    &attribute.name,
                    &attribute.pattern,
                    false,
                    &refs,
                )?);
            }
            let section_blocks = append_section_xdto(
                family,
                &facts.name,
                &item.members.sections,
                &refs,
                &mut attribute_lines,
            )?;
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
        xdto.push(chart.xdto(&context.common, &refs)?);
    }
    super::document_journals::append_caches(journals, &all, &mut sections, &mut synonyms)?;
    super::sequences::append_caches(sequences, &mut sections, &mut sets)?;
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
    super::nonpersistent::append_type_index(plain_owners, &all, &mut sections)?;
    let mut register_help = Vec::new();
    super::business_task::append_caches(
        business_task,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
        &mut register_help,
    )?;
    information_registers::append_caches(
        information_registers,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
        &mut register_help,
    )?;
    accumulation_registers::append_caches(
        accumulation_registers,
        &all,
        &mut sections,
        &mut sets,
        &mut synonyms,
    )?;
    if !enumerations.is_empty() {
        let order = iteration_order(enumerations.iter().map(|item| item.facts.uuid.as_str()))?;
        sections.push(Section {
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
                        .context("input enumeration")?;
                    Ok(Entry {
                        object: uuid.to_owned(),
                        types: enum_type_slots(&item.facts)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?,
        });
    }
    let mut deferred_enum_help = Vec::new();
    for enumeration in enumerations {
        let facts = &enumeration.facts;
        sets.add_object(
            &facts.kind,
            &enum_type_slots(facts)?
                .into_iter()
                .map(|slot| (slot.index, slot.type_id))
                .collect::<Vec<_>>(),
        )?;
        let entry = HelpProps::enum_entry(facts)?;
        if entry
            .props
            .iter()
            .any(|(key, _)| key == ibcmd_restructure::service_cache::ENUM_QUICK_CHOICE_PROPERTY)
        {
            help.entries.push(entry);
        } else {
            deferred_enum_help.push(entry);
        }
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
    // Catalog, Document and QuickChoice Enum precede DataProcessor and Report.
    // Reference-only Enum follows common forms, before subsystems and exchanges.
    help.entries.extend(plain_help);
    help.entries.extend(register_help);
    help.entries.extend(form_help);
    super::nonpersistent::presentations(plain_owners, &mut synonyms, &all)?;
    super::forms::add_presentations(common_forms, &mut synonyms, &all)?;
    help.entries.extend(deferred_enum_help);
    help.entries.extend_from_slice(subsystem_help);
    help.entries.extend(exchange_help);
    help.entries.extend_from_slice(command_group_help);
    constants::append_caches(constants, &all, &mut sections, &mut sets, &mut synonyms)?;
    if !exchange_plans.is_empty() {
        let order = iteration_order(exchange_plans.iter().map(|plan| plan.facts.uuid.as_str()))?;
        sections.push(Section {
            class: class_of_kind(exchange_plan::KIND)
                .context("missing ExchangePlan class")?
                .to_owned(),
            entries: order
                .into_iter()
                .map(|id| {
                    Ok(Entry {
                        object: id.to_owned(),
                        types: exchange_types
                            .remove(id)
                            .context("missing exchange type slots")?,
                    })
                })
                .collect::<Result<Vec<_>>>()?,
        });
    }
    if !filters.is_empty() {
        super::filter_criteria::append(
            filters,
            &all,
            &mut sections,
            &mut table_names,
            &mut synonyms,
            service,
        )?;
        service.insert(rows::NAMES_TABLES, table_names.render());
    }
    generated_types::append(generated_owners, &all, &mut sections, &mut sets)?;
    external_sources::append_index(external_owners, &all, &mut sections)?;
    nested_external_sources::append_types(external_graphs, &mut sections)?;
    help.entries.extend(external_help.entries);
    // The form role phase follows the owner families, including command
    // groups, before type dependencies and the global key (07dbfe433).
    help.entries.extend(owned_form_help);
    if schema.generation().is_some() {
        sections.sort_by_key(|section| {
            section.class == ibcmd_restructure::schema::account_chart_layout::CLASS
        });
        help.entries
            .extend(spreadsheet_help.into_iter().map(|key| HelpEntry {
                key,
                props: vec![(
                    "26".into(),
                    Brace::List(vec![Brace::str("N"), Brace::num(0)]),
                )],
            }));
        help.entries.sort_by_key(|entry| {
            account_charts
                .iter()
                .any(|chart| chart.facts.uuid == entry.key)
        });
    }
    let index = ordered_type_index(sections)?;
    // Native inserts the declared-use dependency tail after the metadata walk.
    let [global] = <[_; 1]>::try_from(global_help)
        .map_err(|_| anyhow::anyhow!("unrepresented initial global property seed"))?;
    type_dependencies.append(&mut help.entries, global)?;
    let help = ordered_help(help.entries)?;
    service.insert(rows::TYPE_INDEX, index.render());
    let mut recorders = Vec::new();
    for register in information_registers {
        if let Some(owner) = register.recorder_owner(&created)? {
            recorders.push(owner);
        }
    }
    for register in accumulation_registers {
        recorders.push(register.recorder_owner(&created)?);
    }
    for register in calculation_registers {
        recorders.push(register.recorder_owner(&created)?);
    }
    for register in accounting_registers {
        recorders.push(register.recorder_owner(&created)?);
    }
    let recorder_order = created
        .iter()
        .filter(|doc| doc.kind == ObjectKind::Document)
        .map(|doc| doc.uuid.clone())
        .collect::<Vec<_>>();
    service.insert(
        rows::OWNER_MAP,
        OwnerMap::initial_relations(recorders, owner_entries, &recorder_order)?.render(),
    );
    service.insert(rows::TYPE_SETS, sets.render());
    service.insert(rows::HELP_PROPS, help.render());
    if !subsystem_explanations.is_empty() {
        synonyms.prepend_initial_explanations(subsystem_explanations, &all, &kind_of_class)?;
    }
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
    let accounting = accounting_registers
        .iter()
        .map(|register| register.xdto(account_charts, &created, &refs, &context.common))
        .collect::<Result<Vec<_>>>()?;
    let mut model =
        XdtoModel::initial_objects_with_charts(&xdto, &enum_types, &deferred, &accounting)?;
    nested_external_sources::append_xdto(external_graphs, &mut model)?;
    for register in information_registers {
        register.append_xdto(&created, &refs, &context.common, &mut model)?;
    }
    for register in accumulation_registers {
        register.append_xdto(&created, &refs, &context.common, &mut model)?;
    }
    for sequence in sequences {
        sequence.append_xdto(&context.refs, &refs, &context.common, &mut model)?;
    }
    constants::append_xdto(constants, &refs, &mut model)?;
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

/// The standalone nested-source projection appends to an empty seed. The
/// native first publication inserts its reference properties before the
/// global owner and renders them in the ordinary map iteration order.
pub(super) fn order_compact_external_help(input: &[u8]) -> Result<Vec<u8>> {
    let mut entries = HelpProps::parse(input)?.entries;
    ensure!(
        entries.first().is_some_and(|entry| entry.key == NIL_UUID),
        "missing initial global property owner"
    );
    entries.rotate_left(1);
    Ok(ordered_help(entries)?.render())
}

fn ordered_help(entries: Vec<HelpEntry>) -> Result<HelpProps> {
    let order = iteration_order(entries.iter().map(|entry| entry.key.as_str()))?
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut by_key = BTreeMap::new();
    for entry in entries {
        ensure!(
            by_key.insert(entry.key.clone(), entry).is_none(),
            "duplicate initial HelpProps owner"
        );
    }
    Ok(HelpProps {
        entries: order
            .into_iter()
            .map(|key| {
                by_key
                    .remove(&key)
                    .context("missing initial HelpProps owner")
            })
            .collect::<Result<_>>()?,
    })
}

pub(super) fn append_section_types<'a>(
    kind: &str,
    owners: impl Iterator<Item = &'a crate::restructure::caches::facts::ObjectFacts>,
    sections: &mut Vec<Section>,
) -> Result<()> {
    let nested: Vec<_> = owners.flat_map(|owner| &owner.sections).collect();
    if nested.is_empty() {
        return Ok(());
    }
    let by_id: BTreeMap<_, _> = nested.iter().map(|s| (s.uuid.as_str(), *s)).collect();
    let order = iteration_order(nested.iter().map(|s| s.uuid.as_str()))?;
    let entries = order
        .into_iter()
        .map(|id| {
            by_id
                .get(id)
                .map(|s| section_entry(s))
                .context("missing tabular section")
        })
        .collect::<Result<Vec<_>>>()?;
    sections.push(Section {
        class: tabular_class(kind)
            .context("missing section class")?
            .to_owned(),
        entries,
    });
    Ok(())
}

fn ordered_type_index(sections: Vec<Section>) -> Result<TypeIndex> {
    let section_order = iteration_order(sections.iter().map(|section| section.class.as_str()))?;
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
