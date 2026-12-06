//! First-configuration service state, independently of a storage backend.
//!
//! The input is an explicitly empty active configuration, not an invented
//! previous generation. The executor must publish these rows, the schema and
//! configuration promotion together under its own snapshot/transaction guard.

mod account_charts;
mod accounting_registers;
mod accumulation_registers;
mod additional_indexes;
mod business_task;
mod calculation_families;
mod characteristic_charts;
mod closed_descriptors;
mod command_groups;
mod common_commands;
mod constants;
mod document_journals;
mod enumerations;
mod exchange_plans;
pub use exchange_plans::{
    RegistrationOwner, retained_registration_owners, retained_structural_registration_owners,
};
mod existing_enum_order;
mod existing_owned_forms;
mod existing_owned_templates;
mod existing_root_registry;
mod existing_style;
mod external_sources;
mod filter_criteria;
mod forms;
mod functional_option_stores;
mod functional_options;
pub use functional_option_stores::FunctionalOptionStoreInputs;
pub use functional_options::{
    functional_option_content_changed, functional_option_transition_changes,
};
mod generated_types;
pub(crate) mod information_registers;
mod nested_external_sources;
mod nonpersistent;
mod owned_descriptors;
mod owned_forms;
mod physical;
mod registry_only;

/// The initial physical traversal reserves one unregistered name after
/// Consts for each characteristic and account chart. Share the same count
/// with the exact-build retained allocation proof.
pub(crate) fn initial_post_constants_reservations(
    characteristic_charts: usize,
    account_charts: usize,
) -> Result<usize> {
    characteristic_charts
        .checked_add(account_charts)
        .context("post-Consts reservation count overflow")
}

/// Root leaf descriptors whose measured layout has no separate body or
/// first-publication runtime record. This is a family classifier, not a
/// permission to apply an existing change.
pub fn is_registry_only_root_leaf_kind(kind: &str) -> bool {
    registry_only::admitted(kind)
        && kind != ibcmd_restructure::service_cache::WebSocketClientLayout::KIND
}
mod resources;
mod roles;
mod root_assets;
mod scheduled_jobs;
mod seeds;
mod sequences;
mod subsystems;
mod type_dependencies;
mod websocket_clients;

pub use existing_enum_order::{
    EnumOrderTransition, ExistingEnumOrderInput, ExistingEnumOrderProjection,
    project_existing_enum_order,
};
pub use existing_owned_forms::{
    ExistingOwnedFormsInput, ExistingOwnedFormsProjection, owned_form_body_suffix,
    owned_form_members, owned_form_owner_supported, owned_form_reference_changed,
    owned_form_reference_property, owned_form_root_footer_refresh, project_existing_owned_forms,
};
pub use existing_owned_templates::{
    ExistingOwnedTemplatesInput, ExistingOwnedTemplatesProjection, owned_template_owner_supported,
    project_existing_owned_templates,
};
pub use existing_root_registry::{
    ExistingRootRegistryInput, ExistingRootRegistryProjection, RootDefaultRoleChange,
    RootLeafChange, RootLeafModification, RootLeafService, optional_root_leaf_body_suffix,
    project_existing_root_registry, project_existing_root_registry_with_option_stores,
};
pub use nested_external_sources::existing_eds::{
    EdsOwnerState, ExistingEdsCacheInput, ExistingEdsCachePlan, project_existing_eds_fields,
};
pub use resources::{ExistingResourceInventory, ExistingTemplateInventory};
pub use roles::ExistingRoleRightsInventory;
pub use scheduled_jobs::Job as ScheduledJobDefaults;

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::Layout as RoleLayout;
use ibcmd_compiler_families::compiler::bodies::style::Layout as StyleLayout;
use ibcmd_compiler_families::compiler::families::assets::{
    SourceAssetCodec, SourceAssetRegistry, SourceAssetRole,
};
use ibcmd_metadata_model::metadata_model::{
    brace::NIL_UUID,
    common::{Header, Localized},
    export::{ExportContext, NameIndex, decode_object, object_names, write_document},
    native_text,
    objects::parts::Compat,
    root::export::configuration_service_facts,
    xml::MetadataXml,
};
use ibcmd_restructure::initial::{InitialDateTime, InitialTableRows};
use ibcmd_restructure::service_cache::{
    self as protocol, CATALOG_KIND, COMMON_FORM_KIND, COMMON_MODULE_KIND, COMMON_PICTURE_KIND,
    COMMON_TEMPLATE_KIND, DOCUMENT_KIND, ENUM_KIND, LANGUAGE_KIND, SUBSYSTEM_KIND,
    configuration_rows,
};
use uuid::Uuid;

use crate::metadata_model::brace::parse_row_strict as parse_row;
use crate::restructure::caches::{
    facts::localized_pairs,
    root::{collections, kind_of_class},
};
use crate::restructure::names::{DbNames, deflate};
use crate::restructure::plan::row_bytes;
use crate::restructure::schema::{DbSchema, PhysicalTable};
use crate::si::NewRecord;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootstrapProfile {
    Platform83,
    Platform85,
}

impl BootstrapProfile {
    fn context(self, compatibility: u32) -> Result<ExportContext> {
        let (version, newest) = match self {
            Self::Platform83 => ("2.20", 80327),
            Self::Platform85 => ("2.21", 80501),
        };
        ensure!(
            compatibility <= newest,
            "configuration compatibility {compatibility} is newer than selected platform {newest}"
        );
        let compat = Compat(
            compatibility / 10000,
            (compatibility / 100) % 100,
            compatibility % 100,
        );
        Ok(ExportContext {
            names: NameIndex::default(),
            version: version.into(),
            compat,
        })
    }
}

#[derive(Clone, Debug)]
pub struct BootstrapInput {
    pub active_rows: BTreeMap<String, Vec<u8>>,
    pub staged_rows: BTreeMap<String, Vec<u8>>,
    pub params: BTreeMap<String, Vec<u8>>,
    pub files: BTreeMap<String, Vec<u8>>,
    pub schema: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct BootstrapOptions {
    pub profile: BootstrapProfile,
    pub mobile_generation: Uuid,
    /// Explicit IDs make a plan reproducible. Missing entries receive fresh
    /// IDs once during planning, never while executing a published plan.
    pub cache_generations: BTreeMap<String, Uuid>,
}

impl Default for BootstrapOptions {
    fn default() -> Self {
        Self {
            profile: BootstrapProfile::Platform85,
            mobile_generation: Uuid::new_v4(),
            cache_generations: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceRow {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct BootstrapPlan {
    pub schema: DbSchema,
    pub names: DbNames,
    pub params: Vec<ServiceRow>,
    pub files: Vec<ServiceRow>,
    pub created_tables: Vec<PhysicalTable>,
    /// Complete configuration-generated records in newly created relations.
    /// Executors must consume these together with the exact created definitions.
    pub initial_rows: Vec<InitialTableRows>,
    /// Configuration-generated records in an already existing core relation.
    /// These are independent of newly created application relations.
    pub existing_initial_rows: Vec<InitialTableRows>,
    /// Declared module assets whose bytes the apply moves unchanged. They
    /// do not contribute schema or service-cache entries. This includes
    /// protected modules; this planner does not rewrite their payloads.
    pub asset_rows: Vec<String>,
    /// Platform-specific identity/licensing housekeeping is preserved. It
    /// is not configuration metadata and must never be copied from an oracle.
    pub preserved_platform_state: Vec<&'static str>,
}

fn normalized<'a>(
    table: &str,
    rows: &'a BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, &'a Vec<u8>>> {
    let mut normalized = BTreeMap::new();
    for (name, bytes) in rows {
        ensure!(
            normalized
                .insert(name.to_ascii_lowercase(), bytes)
                .is_none(),
            "{table} contains a duplicate case-insensitive name {name}"
        );
    }
    Ok(normalized)
}

/// Generate a first apply's schema and derived service data. A family whose
/// physical schema or caches are not implemented is refused before a plan is
/// returned; callers must not substitute promotion-only success for that error.
pub fn plan(input: &BootstrapInput, options: &BootstrapOptions) -> Result<BootstrapPlan> {
    plan_with_clock(input, options, None)
}

/// A storage adapter supplies a single calendar clock for generated records.
/// Descriptor-only plans do not need a clock. A seeded Node plan never
/// substitutes an invented or zero date when the caller omits it.
pub fn plan_with_clock(
    input: &BootstrapInput,
    options: &BootstrapOptions,
    clock: Option<InitialDateTime>,
) -> Result<BootstrapPlan> {
    ensure!(
        input.active_rows.is_empty(),
        "bootstrap requires an empty Config"
    );
    let staged = normalized("ConfigSave", &input.staged_rows)?;
    let params = normalized("Params", &input.params)?;
    let files = normalized("Files", &input.files)?;
    let schema = DbSchema::parse(&input.schema)?;
    let names = DbNames::parse(
        &ibcmd_restructure::configuration_service::inflate_complete_row(
            params
                .get(&protocol::DB_NAMES.to_ascii_lowercase())
                .context("bootstrap requires Params.DBNames")?,
        )?,
    )?;
    ensure!(
        names.entries.iter().all(|entry| entry.uuid == NIL_UUID),
        "bootstrap found names of an existing application configuration"
    );
    ensure!(
        !params.keys().any(|name| name.ends_with(protocol::SI_SUFFIX)
            || name.eq_ignore_ascii_case(protocol::SI_VERSIONS)
            || name.starts_with(&protocol::DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase())),
        "bootstrap found existing service information or extensions"
    );
    ensure!(
        !files.contains_key(&protocol::MOBILE_VERSIONS.to_ascii_lowercase()),
        "bootstrap found an existing mobile generation"
    );
    ensure!(
        !files
            .keys()
            .any(|name| external_sources::is_registry_file(name)),
        "bootstrap found an existing external source registry"
    );
    for service in [
        configuration_rows::ROOT,
        configuration_rows::VERSION,
        configuration_rows::VERSIONS,
    ] {
        ensure!(
            staged.contains_key(service),
            "first application needs ConfigSave.{service}"
        );
    }
    use ibcmd_restructure::configuration_service::{
        inflate_complete_row, parse_root_plain, parse_versions_plain,
    };
    for (name, bytes) in &staged {
        if Uuid::parse_str(name).is_ok()
            || [
                configuration_rows::ROOT,
                configuration_rows::VERSION,
                configuration_rows::VERSIONS,
            ]
            .contains(&name.as_str())
        {
            inflate_complete_row(bytes).with_context(|| format!("ConfigSave.{name}"))?;
        }
    }
    let uuid = parse_root_plain(&inflate_complete_row(staged[configuration_rows::ROOT])?)?
        .configuration_uuid;
    let descriptor = staged
        .get(&uuid)
        .context("first application needs the root configuration descriptor")?;
    let root = parse_row(&row_bytes(descriptor))?;
    let root_facts = configuration_service_facts(&root)?;
    ensure!(
        uuid == root_facts.uuid,
        "root and configuration descriptor identities differ"
    );
    let mut context = options.profile.context(root_facts.compatibility)?;
    context.names.add(&object_names("Configuration", &root)?);
    let mut initial_type_owners = BTreeMap::<Uuid, BTreeSet<Uuid>>::new();
    for (kind, objects) in &root_facts.children {
        for object in objects {
            let blob = staged
                .get(object)
                .with_context(|| format!("ConfigSave has no {kind} descriptor {object}"))?;
            let tree = parse_row(&row_bytes(blob))?;
            if kind == exchange_plans::KIND {
                exchange_plans::validate_wire(&tree)?;
            }
            let names = object_names(kind, &tree)?;
            ensure!(
                names.uuid == *object,
                "{kind} descriptor identity {} differs from staged row {object}",
                names.uuid
            );
            let owner = Uuid::parse_str(&names.uuid)?;
            for generated in &names.types {
                for id in [&generated.type_id, &generated.value_id] {
                    ensure!(
                        crate::text::is_uuid_text(id),
                        "invalid initial generated type UUID spelling"
                    );
                    initial_type_owners
                        .entry(Uuid::parse_str(id)?)
                        .or_default()
                        .insert(owner);
                }
            }
            context.names.add(&names);
        }
    }
    let mut owned = owned_forms::InitialOwnedForms::default();
    let mut declared = BTreeSet::from([uuid.clone(), root_facts.module_group_uuid.clone()]);
    for (_, objects) in &root_facts.children {
        for object in objects {
            ensure!(
                declared.insert(object.clone()),
                "root descriptor identity is duplicated"
            );
        }
    }
    for (kind, objects) in &root_facts.children {
        if !owned_form_owner_supported(kind) {
            continue;
        }
        for object in objects {
            let tree = parse_row(&row_bytes(staged[object]))?;
            if kind == document_journals::KIND {
                owned.bind_journal_owner(object, &tree, &staged, &mut context, &mut declared)?;
            } else {
                owned.bind_owner(kind, object, &tree, &staged, &mut context, &mut declared)?;
            }
        }
    }
    let subsystem_roots = root_facts
        .children
        .iter()
        .find(|(kind, _)| kind == SUBSYSTEM_KIND)
        .map(|(_, roots)| roots.as_slice())
        .unwrap_or_default();
    let subsystem_nodes =
        subsystems::bind(subsystem_roots, &uuid, &staged, &mut context, &mut declared)?;
    let owned_descriptors =
        owned_descriptors::bind(&root_facts.children, &staged, &mut context, &mut declared)?;
    owned.bind_eds_owners(&owned_descriptors, &staged, &mut context, &declared)?;
    let mut hidden_external_ids = BTreeSet::new();
    for child in &owned_descriptors {
        if nested_external_sources::is_child(child.kind) {
            if child.kind == ibcmd_restructure::schema::external_data_source_child_layout::DIMENSION_TABLE_KIND {
                let text = row_bytes(staged[&child.id]);
                for id in ibcmd_metadata_model::metadata_model::external_data_source_children::dimension_table_builtin_field_ids(std::str::from_utf8(&text)?)? {
                    ensure!(hidden_external_ids.insert(Uuid::parse_str(&id)?),"duplicate hidden EDS dimension identity across descriptors");
                }
            }
            let tree = parse_row(&row_bytes(staged[&child.id]))?;
            let full = context.names.name(&child.id).context("EDS child scope")?;
            let (prefix, _) = full.rsplit_once('.').context("EDS child name")?;
            let (parent, _) = prefix.rsplit_once('.').context("EDS child parent")?;
            let names = ibcmd_metadata_model::metadata_model::export::owned_object_names(
                child.kind, &tree, parent,
            )?;
            let owner = Uuid::parse_str(&child.id)?;
            for generated in names.types {
                for id in [&generated.type_id, &generated.value_id] {
                    initial_type_owners
                        .entry(Uuid::parse_str(id)?)
                        .or_default()
                        .insert(owner);
                }
            }
        }
    }
    context.names.validate_unique_logical_names()?;
    let version =
        inflate_complete_row(staged[configuration_rows::VERSION]).context("ConfigSave.version")?;
    ibcmd_metadata_model::metadata_model::root::validate_service_version_plain(
        &version,
        root_facts.compatibility,
        &context.version,
    )?;
    let versions = inflate_complete_row(staged[configuration_rows::VERSIONS])
        .context("ConfigSave.versions")?;
    let staged_versions = parse_versions_plain(&versions)?;
    staged_versions.validate_initial_inventory(&staged.keys().cloned().collect())?;
    let mut external_source_files =
        external_sources::plan(&root_facts.children, &staged_versions.generation)?;
    let default_help_language = root_facts.default_language_uuid.clone();
    let mut records = vec![NewRecord {
        uuid: uuid.clone(),
        parent: NIL_UUID.to_owned(),
        kind: 0,
        name: root_facts.name,
        synonyms: escaped_synonyms(localized_pairs(&root_facts.synonym)?),
        flags: (u8::from(root_facts.include_help_in_contents), 0),
    }];
    let mut classes = vec![seeds::CONFIGURATION_CLASS.to_owned()];
    let mut common_forms = Vec::new();
    let mut enumerations = Vec::new();
    let mut exchange_plans = Vec::new();
    let mut scheduled_jobs = Vec::new();
    let mut bots = Vec::new();
    let mut constants = Vec::new();
    let mut sequences = Vec::new();
    let mut journals = Vec::new();
    let mut nonpersistent = Vec::new();
    let mut information_registers = Vec::new();
    let mut accumulation_registers = Vec::new();
    let mut calculation_charts = Vec::new();
    let mut calculation_registers = Vec::new();
    let mut characteristic_charts = Vec::new();
    let mut account_charts = Vec::new();
    let mut business_task_owners = Vec::new();
    let mut accounting_registers = Vec::new();
    let mut functional_options = Vec::new();
    let mut exchange_plan_names = BTreeSet::new();
    let mut exchange_node_ids = BTreeSet::new();
    let mut enumeration_names = BTreeSet::new();
    let mut common_resources = BTreeMap::new();
    let mut common_resource_names = BTreeSet::new();
    let (mut registry_only_headers, physical_commands, physical_templates) = registry_only::verify(
        &root,
        &root_facts.children,
        &staged,
        &context,
        &subsystem_nodes,
        &owned_descriptors,
    )?;
    let existing_initial_rows = websocket_clients::records(
        &root_facts.children,
        &staged,
        &schema,
        options.mobile_generation,
    )?;
    let mut subsystem_owners = Vec::new();
    let mut generated_owners = Vec::new();
    let mut external_graphs = Vec::new();
    let mut filter_owners = Vec::new();
    let mut command_group_owners = Vec::new();
    let mut common_command_owners = Vec::new();
    let mut owned_command_owners = Vec::new();
    let mut physical_objects = Vec::new();
    let mut descriptors = BTreeSet::from([uuid.clone()]);
    let mut kinds = BTreeMap::from([(
        root_facts.module_group_uuid.clone(),
        "Configuration".to_owned(),
    )]);
    for form in &owned.forms {
        descriptors.insert(form.facts.header.uuid.clone());
        kinds.insert(form.facts.header.uuid.clone(), "Form".to_owned());
    }
    for node in &subsystem_nodes {
        if node.parent != uuid {
            ensure!(
                descriptors.insert(node.id.clone()),
                "duplicate nested subsystem descriptor"
            );
            kinds.insert(node.id.clone(), SUBSYSTEM_KIND.to_owned());
        }
    }
    let root_collections = collections(&root);
    let mut help_languages = BTreeMap::new();
    let class_by_kind = root_collections
        .iter()
        .map(|collection| {
            let kind = kind_of_class(&collection.class)
                .with_context(|| format!("bootstrap has no metadata class {}", collection.class))?;
            Ok((kind, collection.class.clone()))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    for (kind, objects) in root_facts.children {
        for object in objects {
            ensure!(
                descriptors.insert(object.clone()),
                "configuration lists descriptor {object} more than once"
            );
            kinds.insert(object.clone(), kind.clone());
            for template in physical_templates.templates(&object) {
                let id = &template.header.uuid;
                ensure!(
                    descriptors.insert(id.clone())
                        && kinds
                            .insert(
                                id.clone(),
                                ibcmd_restructure::service_cache::TEMPLATE_KIND.to_owned()
                            )
                            .is_none()
                        && common_resources
                            .insert(id.clone(), template.clone())
                            .is_none(),
                    "initial physical owned Template identity is duplicated"
                );
            }
            let blob = staged
                .get(&object)
                .with_context(|| format!("ConfigSave has no {kind} descriptor {object}"))?;
            let (header, flags) = match kind.as_str() {
                LANGUAGE_KIND | COMMON_MODULE_KIND => {
                    let (header, language) = decoded_header(&kind, blob, &context)?;
                    if let Some(language) = language {
                        help_languages.insert(object.clone(), language);
                    }
                    (header, (0, 0))
                }
                SUBSYSTEM_KIND => {
                    let index = crate::restructure::caches::registry::initial_class(
                        &mut classes,
                        class_by_kind
                            .get(SUBSYSTEM_KIND)
                            .context("root has no subsystem class")?,
                    )?;
                    for node in subsystem_nodes.iter().filter(|node| node.root == object) {
                        let model = registry_only_headers
                            .remove(&node.id)
                            .and_then(|verified| verified.subsystem)
                            .context("subsystem lacks complete verified descriptor")?;
                        records.push(subsystems::record(node, &model, index));
                        subsystem_owners.push(model);
                    }
                    continue;
                }
                kind if registry_only::verified_kind(kind) => {
                    let verified = registry_only_headers
                        .remove(&object)
                        .context("registry-only owner lacks its verified descriptor")?;
                    if let Some(external) = verified.external_source {
                        let graph = nested_external_sources::Graph::bind(
                            external,
                            &mut registry_only_headers,
                        )?;
                        records.extend(graph.records(
                            &uuid,
                            &mut classes,
                            &mut descriptors,
                            &mut kinds,
                            Some(&owned),
                        )?);
                        generated_owners.push(
                            verified
                                .generated
                                .context("EDS root generated types missing")?,
                        );
                        external_graphs.push(graph);
                        continue;
                    }
                    if let Some(sequence) = verified.sequence {
                        ensure!(
                            sequence.header.uuid == object,
                            "Sequence descriptor identity differs from staged owner"
                        );
                        records.extend(sequence.records(&mut classes, &uuid)?);
                        sequences.push(sequence);
                        continue;
                    }
                    if let Some(journal) = verified.journal {
                        ensure!(
                            journal.header.uuid == object,
                            "DocumentJournal identity differs from staged owner"
                        );
                        records.extend(journal.records(&mut classes, &uuid)?);
                        records.extend(owned.records(
                            &object,
                            ibcmd_restructure::schema::document_journal_layout::FORM_CLASS,
                            &mut classes,
                        )?);
                        journals.push(journal);
                        continue;
                    }
                    if let Some(owner) = verified.nonpersistent {
                        ensure!(
                            owner.facts.uuid == object,
                            "nonpersistent descriptor identity differs from staged owner"
                        );
                        for template in &owner.templates {
                            let id = &template.header.uuid;
                            ensure!(
                                descriptors.insert(id.clone())
                                    && kinds.insert(id.clone(), "Template".to_owned()).is_none()
                                    && common_resources
                                        .insert(id.clone(), template.clone())
                                        .is_none(),
                                "initial owned Template identity is duplicated"
                            );
                        }
                        records.extend(
                            crate::restructure::caches::registry::initial_object_records_with(
                                &mut classes,
                                kind,
                                &owner.facts,
                                &owner.members,
                                &uuid,
                                &mut |class, classes| {
                                    let mut result = owned.records(&object, class, classes)?;
                                    result.extend(owner.template_records(class, classes)?);
                                    Ok(result)
                                },
                            )?,
                        );
                        nonpersistent.push(owner);
                        continue;
                    }
                    if let Some(register) = verified.information_register {
                        ensure!(
                            register.header.uuid == object,
                            "information register identity differs from staged owner"
                        );
                        records.extend(register.records(&mut classes, &uuid, &owned)?);
                        owned_command_owners.extend(register.commands.iter().cloned());
                        information_registers.push(register);
                        continue;
                    }
                    if let Some(register) = verified.accumulation_register {
                        ensure!(
                            register.header.uuid == object,
                            "accumulation register identity differs from staged owner"
                        );
                        records.extend(register.records(&mut classes, &uuid, &owned)?);
                        accumulation_registers.push(register);
                        continue;
                    }
                    if let Some(chart) = verified.characteristic_chart {
                        ensure!(
                            chart.facts.uuid == object,
                            "characteristic chart identity differs from staged owner"
                        );
                        records.push(chart.record(&mut classes, &uuid)?);
                        records.extend(owned.records_for_parent(&object, &mut classes)?);
                        records.extend(physical_templates.records(&object, &mut classes)?);
                        characteristic_charts.push(chart);
                        continue;
                    }
                    if let Some(chart) = verified.account_chart {
                        ensure!(
                            chart.facts.uuid == object,
                            "account chart identity differs from staged owner"
                        );
                        records.push(chart.record(&mut classes, &uuid)?);
                        records.extend(owned.records_for_parent(&object, &mut classes)?);
                        records.extend(physical_templates.records(&object, &mut classes)?);
                        account_charts.push(chart);
                        continue;
                    }
                    if let Some(chart) = verified.calculation_chart {
                        ensure!(
                            chart.facts.uuid == object,
                            "calculation chart identity differs from staged owner"
                        );
                        records.push(chart.record(&mut classes, &uuid)?);
                        records.extend(owned.records_for_parent(&object, &mut classes)?);
                        records.extend(physical_templates.records(&object, &mut classes)?);
                        calculation_charts.push(chart);
                        continue;
                    }
                    if let Some(register) = verified.calculation_register {
                        ensure!(
                            register.header.uuid == object,
                            "calculation register identity differs from staged owner"
                        );
                        records.push(register.record(&mut classes, &uuid)?);
                        records.extend(owned.records_for_parent(&object, &mut classes)?);
                        calculation_registers.push(register);
                        continue;
                    }
                    if let Some(owner) = verified.business_task {
                        ensure!(
                            owner.header.uuid == object,
                            "process/task identity differs from staged owner"
                        );
                        records.extend(owner.records(&mut classes, &uuid)?);
                        records.extend(owned.records_for_parent(&object, &mut classes)?);
                        records.extend(physical_templates.records(&object, &mut classes)?);
                        business_task_owners.push(owner);
                        continue;
                    }
                    if let Some(register) = verified.accounting_register {
                        ensure!(
                            register.header.uuid == object,
                            "accounting register identity differs from staged owner"
                        );
                        records.extend(register.records(&mut classes, &uuid, &owned)?);
                        accounting_registers.push(register);
                        continue;
                    }
                    if kind == ibcmd_restructure::schema::bot_queue::KIND {
                        bots.push(object.clone());
                    }
                    if let Some(job) = verified.scheduled_job {
                        scheduled_jobs.push(job);
                    }
                    if let Some(generated) = verified.generated {
                        generated_owners.try_reserve(1)?;
                        generated_owners.push(generated);
                    }
                    if let Some(group) = verified.command_group {
                        command_group_owners.try_reserve(1)?;
                        command_group_owners.push(group);
                    }
                    let mut flags = (0, 0);
                    if let Some(form) = verified.common_form {
                        flags = forms::registry_flags(&form);
                        common_forms.push(form);
                    }
                    if let Some(constant) = verified.constant {
                        flags.1 = u8::from(constant.use_standard_commands);
                        constants.push(constant);
                    }
                    if let Some(option) = verified.functional_option {
                        functional_options.push(option);
                    }
                    if let Some(command) = verified.common_command {
                        flags.0 = u8::from(command.include_help_in_contents);
                        common_command_owners.try_reserve(1)?;
                        common_command_owners.push(command);
                    }
                    if let Some(filter) = verified.filter {
                        flags.1 = u8::from(filter.use_standard_commands);
                        filter_owners.try_reserve(1)?;
                        filter_owners.push(filter);
                    }
                    (verified.header, flags)
                }
                COMMON_PICTURE_KIND | COMMON_TEMPLATE_KIND => {
                    let resource = resources::decode(&kind, blob, &context)?;
                    let header = resource.header.clone();
                    ensure!(
                        common_resource_names.insert((kind.clone(), header.name.to_lowercase())),
                        "common resource name is ambiguous within its metadata family"
                    );
                    common_resources.insert(object.clone(), resource);
                    // Independent mixed native 27/85 measurements keep these
                    // registry flags zero for every picture availability pair.
                    (header, (0, 0))
                }
                ENUM_KIND => {
                    let enumeration =
                        enumerations::decode(blob, &context, &physical_templates, &owned)?;
                    ensure!(
                        enumeration.facts.uuid == object,
                        "Enum descriptor identity differs from staged row"
                    );
                    ensure!(
                        enumeration_names.insert(enumeration.facts.name.to_lowercase()),
                        "enumeration name is ambiguous"
                    );
                    records.extend(
                        enumeration.records(
                            &mut classes,
                            &uuid,
                            class_by_kind
                                .get(kind.as_str())
                                .context("root has no enum class")?,
                        )?,
                    );
                    records.extend(owned.records_for_parent(&object, &mut classes)?);
                    records.extend(physical_templates.records(&object, &mut classes)?);
                    enumerations.push(enumeration);
                    continue;
                }
                exchange_plans::KIND => {
                    let content_name = format!("{object}.{}", exchange_plans::CONTENT_SUFFIX);
                    let exchange = exchange_plans::decode(
                        blob,
                        staged.get(&content_name).map(|row| row.as_slice()),
                        &context,
                        &physical_templates,
                        &owned,
                    )?;
                    ensure!(
                        exchange.facts.uuid == object,
                        "ExchangePlan descriptor identity differs from staged row"
                    );
                    ensure!(
                        exchange_plan_names.insert(exchange.facts.name.to_lowercase()),
                        "exchange plan name is ambiguous"
                    );
                    ensure!(
                        exchange_node_ids.insert(exchange.this_node),
                        "exchange plans share a ThisNode identity"
                    );
                    records.extend(
                        crate::restructure::caches::registry::initial_object_records_with(
                            &mut classes,
                            &kind,
                            &exchange.facts,
                            &exchange.members,
                            &uuid,
                            &mut |class, classes| {
                                let mut records = owned.records(&object, class, classes)?;
                                records.extend(resources::initial_template_records(
                                    &object,
                                    physical_templates.templates(&object),
                                    class,
                                    classes,
                                )?);
                                Ok(records)
                            },
                        )?,
                    );
                    exchange_plans.push(exchange);
                    continue;
                }
                CATALOG_KIND | DOCUMENT_KIND => {
                    let tree = parse_row(&row_bytes(blob))?;
                    decode_object(&kind, &tree, &context)
                        .with_context(|| format!("invalid {kind} descriptor {object}"))?;
                    let facts =
                        crate::restructure::caches::facts::ObjectFacts::parse(&kind, &tree)?;
                    ensure!(
                        facts.uuid == object,
                        "{kind} descriptor identity differs from staged row {object}"
                    );
                    let members =
                        crate::restructure::caches::members::Members::parse(&kind, &tree)?;
                    for command in physical_commands.commands(&object) {
                        ensure!(
                            kinds
                                .insert(
                                    command.header.uuid.clone(),
                                    protocol::command_service_cache::OWNED_COMMAND_KIND.to_owned(),
                                )
                                .is_none(),
                            "physical command has a competing metadata owner"
                        );
                        owned_command_owners.push(command.clone());
                    }
                    records.extend(
                        crate::restructure::caches::registry::initial_object_records_with(
                            &mut classes,
                            &kind,
                            &facts,
                            &members,
                            &uuid,
                            &mut |class, classes| {
                                let mut result = owned.records(&object, class, classes)?;
                                result.extend(physical_commands.records(&object, class, classes)?);
                                result.extend(resources::initial_template_records(
                                    &object,
                                    physical_templates.templates(&object),
                                    class,
                                    classes,
                                )?);
                                Ok(result)
                            },
                        )?,
                    );
                    physical_objects.push((kind.clone(), facts, members));
                    continue;
                }
                other => bail!(
                    "first-application schema/service generation for {other} is not implemented"
                ),
            };
            ensure!(
                header.uuid == object,
                "{kind} descriptor identity {} differs from staged row {object}",
                header.uuid
            );
            let index = crate::restructure::caches::registry::initial_class(
                &mut classes,
                class_by_kind
                    .get(kind.as_str())
                    .with_context(|| format!("root has no class for {kind}"))?,
            )?;
            records.push(NewRecord {
                uuid: object.clone(),
                parent: uuid.clone(),
                kind: index,
                name: header.name,
                synonyms: escaped_synonyms(header.synonym),
                flags,
            });
            if ibcmd_metadata_model::metadata_model::simple::specialized_form_owner(&kind) {
                records.extend(owned.records_for_parent(&object, &mut classes)?);
            }
        }
    }
    ensure!(
        registry_only_headers.is_empty(),
        "unused verified registry-only descriptor"
    );
    let mut registry_identities = BTreeSet::new();
    for record in &records {
        ensure!(
            crate::text::is_uuid_text(&record.uuid),
            "invalid metadata registry UUID spelling"
        );
        let id = Uuid::parse_str(&record.uuid)?;
        ensure!(
            !id.is_nil() && registry_identities.insert(id),
            "metadata registry identities are invalid or duplicated"
        );
    }
    // Subsystem membership may refer to inline metadata children as well as
    // root descriptors. The platform rejects nil and unresolved content, so
    // prove the closed, actually published identity graph, not just spelling.
    for subsystem in &subsystem_owners {
        for member in &subsystem.content {
            ensure!(
                crate::text::is_uuid_text(member)
                    && registry_identities.contains(&Uuid::parse_str(member)?),
                "subsystem {} content has no registered metadata identity {member}",
                subsystem.header.uuid
            );
        }
    }
    let declared_identities = declared
        .iter()
        .map(|id| {
            ensure!(
                crate::text::is_uuid_text(id),
                "invalid declared metadata UUID spelling"
            );
            Ok(Uuid::parse_str(id)?)
        })
        .collect::<Result<BTreeSet<_>>>()?;
    for enumeration in &enumerations {
        let owner = Uuid::parse_str(&enumeration.facts.uuid)?;
        for generated in &enumeration.facts.generated {
            for id in [&generated.type_id, &generated.value_id] {
                let id = Uuid::parse_str(id)?;
                ensure!(
                    !registry_identities.contains(&id)
                        && !declared_identities.contains(&id)
                        && initial_type_owners
                            .get(&id)
                            .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                    "initial enumeration generated identity aliases metadata or another owner"
                );
            }
        }
    }
    for exchange in &exchange_plans {
        let owner = Uuid::parse_str(&exchange.facts.uuid)?;
        ensure!(
            !registry_identities.contains(&exchange.this_node)
                && !declared_identities.contains(&exchange.this_node)
                && !initial_type_owners.contains_key(&exchange.this_node),
            "ExchangePlan ThisNode aliases a metadata or generated identity"
        );
        for id in &exchange.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "exchange plan generated identity aliases metadata or another owner"
            );
        }
    }
    for generated in &generated_owners {
        let owner = Uuid::parse_str(&generated.owner)?;
        for slot in generated.slots() {
            for id in [&slot.type_id, &slot.value_id] {
                let id = Uuid::parse_str(id)?;
                ensure!(
                    !registry_identities.contains(&id)
                        && !declared_identities.contains(&id)
                        && initial_type_owners
                            .get(&id)
                            .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                    "initial generated identity aliases metadata or another owner"
                );
            }
        }
    }
    for graph in &external_graphs {
        graph.validate_generated(
            &initial_type_owners,
            &registry_identities,
            &declared_identities,
        )?;
    }
    ensure!(
        hidden_external_ids
            .iter()
            .all(|id| !registry_identities.contains(id)
                && !declared_identities.contains(id)
                && !initial_type_owners.contains_key(id)),
        "hidden EDS dimension identity aliases published metadata"
    );
    for constant in &constants {
        let owner = Uuid::parse_str(&constant.uuid)?;
        for id in &constant.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial constant generated identity aliases metadata or another owner"
            );
        }
    }
    for sequence in &sequences {
        let owner = Uuid::parse_str(&sequence.header.uuid)?;
        for id in &sequence.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial Sequence generated identity aliases metadata or another owner"
            );
        }
    }
    for journal in &journals {
        let owner = Uuid::parse_str(&journal.header.uuid)?;
        for id in &journal.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial DocumentJournal generated identity aliases metadata or another owner"
            );
        }
    }
    for item in &nonpersistent {
        let owner = Uuid::parse_str(&item.facts.uuid)?;
        for id in &item.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial nonpersistent generated identity aliases metadata or another owner"
            );
        }
    }
    for register in &information_registers {
        let owner = Uuid::parse_str(&register.header.uuid)?;
        for id in &register.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial information register generated identity aliases metadata or another owner"
            );
        }
    }
    for register in &accumulation_registers {
        let owner = Uuid::parse_str(&register.header.uuid)?;
        for id in &register.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial accumulation register generated identity aliases metadata or another owner"
            );
        }
    }
    for (id, identities) in characteristic_charts
        .iter()
        .map(|c| (&c.facts.uuid, &c.generated_identities))
        .chain(
            calculation_charts
                .iter()
                .map(|c| (&c.facts.uuid, &c.generated_identities)),
        )
        .chain(
            calculation_registers
                .iter()
                .map(|r| (&r.header.uuid, &r.generated_identities)),
        )
    {
        let owner = Uuid::parse_str(id)?;
        for identity in identities {
            ensure!(
                !registry_identities.contains(identity)
                    && !declared_identities.contains(identity)
                    && initial_type_owners
                        .get(identity)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial characteristic chart or calculation generated identity aliases metadata or another owner"
            );
        }
    }
    for chart in &account_charts {
        let owner = Uuid::parse_str(&chart.facts.uuid)?;
        for id in &chart.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial account chart generated identity aliases metadata or another owner"
            );
        }
    }
    for item in &business_task_owners {
        if item.is_task() {
            let tree = parse_row(&row_bytes(staged[&item.header.uuid]))?;
            for id in ibcmd_metadata_model::metadata_model::objects::task_reserved_uuids(&tree)? {
                let raw = id.hyphenated().to_string();
                let builtin =
                    ibcmd_metadata_model::metadata_model::types::builtin_type_qname(&raw).is_some();
                ensure!(
                    !registry_identities.contains(&id)
                        && !declared_identities.contains(&id)
                        && !initial_type_owners.contains_key(&id)
                        && context.names.name(&raw).is_none()
                        && context.names.type_name(&raw).is_none()
                        && !business_task_owners
                            .iter()
                            .any(|owner| owner.owns_route_point(id))
                        && !classes.contains(&raw)
                        && kind_of_class(&raw).is_none()
                        && !protocol::TYPE_SET_ORDER.contains(&raw.as_str())
                        && !protocol::GLOBAL_PROPERTY_IDS.contains(&raw.as_str())
                        && raw != protocol::TYPE_PATTERN_CLASS
                        && !builtin,
                    "Task reserved UUID aliases a registered metadata or service identity"
                );
            }
        }
        let owner = Uuid::parse_str(&item.header.uuid)?;
        for id in &item.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial process/task generated identity aliases metadata or another owner"
            );
        }
    }
    for register in &accounting_registers {
        let owner = Uuid::parse_str(&register.header.uuid)?;
        for id in &register.generated_identities {
            ensure!(
                !registry_identities.contains(id)
                    && !declared_identities.contains(id)
                    && initial_type_owners
                        .get(id)
                        .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                "initial accounting register generated identity aliases metadata or another owner"
            );
        }
    }
    for filter in &filter_owners {
        let owner = Uuid::parse_str(&filter.owner)?;
        for slot in &filter.slots {
            for id in [&slot.type_id, &slot.value_id] {
                let id = Uuid::parse_str(id)?;
                ensure!(
                    !registry_identities.contains(&id)
                        && !declared_identities.contains(&id)
                        && initial_type_owners
                            .get(&id)
                            .is_some_and(|owners| owners.len() == 1 && owners.contains(&owner)),
                    "initial filter generated identity aliases metadata or another owner"
                );
            }
        }
    }
    for record in &records {
        ibcmd_metadata_model::metadata_model::common::validate_registry_identity(
            &record.name,
            &record.synonyms,
        )
        .with_context(|| format!("invalid initial metadata identity {}", record.uuid))?;
    }
    let style_reference_types: BTreeMap<_, _> = kinds
        .iter()
        .filter(|(_, kind)| *kind == StyleLayout::ITEM_KIND)
        .map(|(id, kind)| {
            let name = context
                .names
                .name(id)
                .and_then(|name| name.split_once('.'))
                .filter(|(prefix, _)| *prefix == kind)
                .map(|(_, name)| name)
                .context("declared StyleItem name is missing")?;
            Ok((id.clone(), name.to_owned()))
        })
        .collect::<Result<_>>()?;
    let mut asset_rows = Vec::new();
    let mut has_help_assets = false;
    for name in staged.keys() {
        if Uuid::parse_str(name).is_ok() {
            ensure!(
                descriptors.contains(name),
                "ConfigSave holds unlisted descriptor {name}"
            );
        } else if ![
            configuration_rows::ROOT,
            configuration_rows::VERSION,
            configuration_rows::VERSIONS,
        ]
        .contains(&name.as_str())
        {
            let (owner, suffix) = name
                .rsplit_once('.')
                .with_context(|| format!("unclassified staged row {name}"))?;
            let kind = kinds
                .get(owner)
                .with_context(|| format!("staged row {name} has no metadata owner"))?;
            if kind == exchange_plans::KIND && suffix == exchange_plans::CONTENT_SUFFIX {
                ensure!(
                    exchange_plans.iter().any(|plan| plan.facts.uuid == owner),
                    "unrepresented exchange plan content body"
                );
                // The strict content decoder already validated all members;
                // physical lowering binds them to the created relations.
                asset_rows.push(name.clone());
                continue;
            }
            if additional_indexes::handles(kind, suffix) {
                additional_indexes::validate(owner, staged[name])
                    .with_context(|| format!("invalid initial additional-index body {name}"))?;
                asset_rows.push(name.clone());
                continue;
            }
            if let Some(resource) = common_resources.get(owner) {
                resources::validate(kind, resource, suffix, staged[name], &style_reference_types)
                    .with_context(|| format!("invalid common resource body {name}"))?;
                asset_rows.push(name.clone());
                continue;
            }
            if kind == StyleLayout::KIND {
                // Registry verification already proved the complete body and
                // its closed references before any service record is emitted.
                ensure!(suffix == StyleLayout::SUFFIX, "unknown Style row suffix");
                asset_rows.push(name.clone());
                continue;
            }
            let route = SourceAssetRegistry
                .route_by_suffix(kind, suffix)
                .with_context(|| format!("staged row {name} is not a declared asset of {kind}"))?;
            if route.role() == SourceAssetRole::Schedule {
                ensure!(
                    scheduled_jobs
                        .iter()
                        .any(|job| job.uuid == owner && job.has_schedule()),
                    "unvalidated ScheduledJob schedule asset"
                );
                asset_rows.push(name.clone());
                continue;
            }
            if kind == RoleLayout::KIND && route.role() == SourceAssetRole::Rights {
                // Registry verification has already checked the complete
                // native rights body and all its references.
                asset_rows.push(name.clone());
                continue;
            }
            if route.role() == SourceAssetRole::Help
                && route.codec() == SourceAssetCodec::Help
                && matches!(kind.as_str(), CATALOG_KIND | DOCUMENT_KIND)
            {
                resources::validate_help(staged[name])
                    .with_context(|| format!("invalid initial help body {name}"))?;
                has_help_assets = true;
                asset_rows.push(name.clone());
                continue;
            }
            if route.role() == SourceAssetRole::Flowchart
                && kind == ibcmd_restructure::schema::business_task_layout::BUSINESS_PROCESS
            {
                ensure!(
                    business_task_owners
                        .iter()
                        .any(|item| item.header.uuid == owner && item.has_flowchart()),
                    "unvalidated business process flowchart asset"
                );
                asset_rows.push(name.clone());
                continue;
            }
            if root_assets::handles(route.role()) {
                let forms = common_forms
                    .iter()
                    .map(|form| form.header.uuid.as_str())
                    .collect();
                root_assets::validate(route.role(), staged[name], &forms)
                    .with_context(|| format!("invalid initial interface asset {name}"))?;
                asset_rows.push(name.clone());
                continue;
            }
            if route.role() == SourceAssetRole::FormModule {
                if kind == COMMON_FORM_KIND {
                    let form = common_forms
                        .iter()
                        .find(|form| form.header.uuid == owner)
                        .context("CommonForm body has no verified declaration")?;
                    ensure!(
                        form.is_managed,
                        "initial ordinary CommonForm body validation is not implemented"
                    );
                }
                forms::validate_body(staged[name], &context)
                    .with_context(|| format!("invalid form bundle {name}"))?;
                asset_rows.push(name.clone());
                continue;
            }
            let admitted = matches!(
                route.role(),
                SourceAssetRole::Module
                    | SourceAssetRole::ObjectModule
                    | SourceAssetRole::ManagerModule
                    | SourceAssetRole::OrdinaryApplicationModule
                    | SourceAssetRole::ExternalConnectionModule
                    | SourceAssetRole::ManagedApplicationModule
                    | SourceAssetRole::SessionModule
            ) || (route.role() == SourceAssetRole::CommandModule
                && (kind == protocol::command_service_cache::COMMON_COMMAND_KIND
                    || (kind == protocol::command_service_cache::OWNED_COMMAND_KIND
                        && physical_commands.contains(owner))))
                || (route.role() == SourceAssetRole::RecordSetModule && kind == sequences::KIND);
            ensure!(
                admitted,
                "first-application service generation for asset {name} ({:?}) is not implemented",
                route.role()
            );
            let blob = staged[name];
            validate_module_payload(blob).with_context(|| format!("module {name}"))?;
            asset_rows.push(name.clone());
        }
    }
    let mut service = seeds::cache_rows();
    let registry = registry_text(&classes, &records);
    parse_row(&registry).context("generated initial registry has invalid brace framing")?;
    crate::si::parse(&registry).context("generated initial registry has invalid record framing")?;
    service.insert(seeds::REGISTRY, registry);
    if !functional_options.is_empty() {
        let registered_classes = records
            .iter()
            .enumerate()
            .map(|(position, record)| {
                Ok((
                    Uuid::parse_str(&record.uuid)?,
                    (
                        classes
                            .get(record.kind)
                            .context("initial registry class missing")?
                            .as_str(),
                        position,
                    ),
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        service.insert(
            protocol::CACHE_CF8B5E0F,
            functional_options::content_cache(&functional_options, &registered_classes)?,
        );
    }
    forms::add(&mut service, &common_forms, &root_collections)?;
    command_groups::add(
        &mut service,
        &command_group_owners,
        &common_command_owners,
        &owned_command_owners,
    )?;
    owned.add_service(
        &mut service,
        physical_objects
            .iter()
            .map(|(_, facts, _)| facts)
            .chain(enumerations.iter().map(|item| &item.facts))
            .chain(exchange_plans.iter().map(|item| &item.facts))
            .chain(characteristic_charts.iter().map(|item| &item.facts))
            .chain(account_charts.iter().map(|item| &item.facts))
            .chain(calculation_charts.iter().map(|item| &item.facts))
            .chain(business_task_owners.iter().map(|item| &item.facts)),
    )?;
    nonpersistent::add_services(&nonpersistent, &owned, &root_collections, &mut service)?;
    let consumed = owned.complete(&staged, &context)?;
    let type_dependencies = type_dependencies::Dependencies::build(
        &constants,
        &physical_objects,
        &sequences,
        &nonpersistent,
        &information_registers,
        &accumulation_registers,
        &generated_owners,
    )?;
    let physical = physical::build(
        physical::PhysicalInput {
            staged: &staged,
            root: &root,
            root_row: staged[configuration_rows::ROOT],
            enumerations: &enumerations,
            exchange_plans: &exchange_plans,
            scheduled_jobs: &scheduled_jobs,
            bots: &bots,
            constants: &constants,
            sequences: &sequences,
            journals: &journals,
            nonpersistent: &nonpersistent,
            information_registers: &information_registers,
            accumulation_registers: &accumulation_registers,
            calculation_charts: &calculation_charts,
            calculation_registers: &calculation_registers,
            characteristic_charts: &characteristic_charts,
            account_charts: &account_charts,
            business_task: &business_task_owners,
            accounting_registers: &accounting_registers,
            functional_options: &functional_options,
            configuration_uuid: &uuid,
            node_clock: clock,
            publication_identity: options.mobile_generation,
            generated_owners,
            external_graphs: &external_graphs,
            filter_owners: &filter_owners,
        },
        names.clone(),
        schema,
        &mut service,
        &consumed,
        &physical_commands,
        &physical_templates,
    )?;
    nested_external_sources::apply_owner_states(
        &mut external_source_files,
        &external_graphs,
        &physical.names,
    )?;
    subsystems::add(&mut service, &subsystem_owners, &root_collections)?;
    owned.add_presentations(&mut service, &root_collections)?;
    forms::order_properties(
        &mut service,
        forms::PropertyTraversal {
            records: &records,
            classes: &classes,
            deferred_owned: &owned
                .forms
                .iter()
                .map(|form| form.facts.header.uuid.as_str())
                .collect(),
            type_dependencies: &type_dependencies,
        },
    )?;
    for (kind, facts, _) in &physical_objects {
        let object_kind = match kind.as_str() {
            CATALOG_KIND => crate::restructure::object::ObjectKind::Catalog,
            DOCUMENT_KIND => crate::restructure::object::ObjectKind::Document,
            _ => unreachable!("admitted physical family"),
        };
        ensure!(
            physical
                .names
                .number_of(&facts.uuid, object_kind.table_kind())
                .is_some(),
            "{kind} descriptor {} was not physically planned",
            facts.uuid
        );
    }
    let mut params = Vec::new();
    // Descriptor-only families can allocate names without creating physical
    // tables. The executor publishes these service rows, so decide from the
    // complete names transition rather than from the count of new tables.
    if physical.names != names {
        params.push(ServiceRow {
            name: protocol::DB_NAMES.to_owned(),
            bytes: physical.names.to_row()?,
        });
        params.push(ServiceRow {
            name: protocol::DB_NAMES_VERSION.into(),
            bytes: crate::restructure::names::version_row(&Uuid::new_v4().to_string()),
        });
    }
    let mut versions = format!("\u{feff}{{0,{}", seeds::CACHE_ORDER.len());
    for &name in seeds::CACHE_ORDER {
        let text = service
            .remove(name)
            .with_context(|| format!("bootstrap cache {name} was not generated"))?;
        params.push(ServiceRow {
            name: name.to_owned(),
            bytes: deflate(&text)?,
        });
        let version = options
            .cache_generations
            .get(name)
            .copied()
            .unwrap_or_else(Uuid::new_v4);
        versions.push_str(&format!(",\"{name}\",{version}"));
    }
    ensure!(
        service.is_empty(),
        "bootstrap generated an unversioned cache row"
    );
    ensure!(
        options
            .cache_generations
            .keys()
            .all(|name| seeds::CACHE_ORDER.contains(&name.as_str())),
        "explicit cache generation names an unknown cache"
    );
    versions.push('}');
    params.push(ServiceRow {
        name: protocol::SI_VERSIONS.into(),
        bytes: versions.into_bytes(),
    });
    let mut files = vec![ServiceRow {
        name: protocol::MOBILE_VERSIONS.into(),
        bytes: format!("\u{feff}{{1,{}}}", options.mobile_generation).into_bytes(),
    }];
    files.extend(external_source_files);
    let mut preserved_platform_state = vec![
        "Params .ui licensing records",
        "Params.ibparams.inf and locale.inf instance identities",
        "_DbCopiesInfoBaseUse platform host descriptions",
        protocol::GC_STATE_UNPROVEN,
    ];
    if has_help_assets {
        if let Some(indexes) = resources::plan_initial_help_search(
            &staged,
            physical_objects.iter().map(|(_, facts, _)| facts),
            &help_languages,
            &default_help_language,
            &staged_versions,
        )? {
            files.extend(indexes);
            preserved_platform_state
                .push("Files HelpSearch native linguistic variants remain unimplemented");
        } else {
            preserved_platform_state
                .push("Files populated help-search HTML text extraction remains unclassified");
        }
    } else if staged.len() > protocol::HELP_SEARCH_REBUILD_ROW_THRESHOLD {
        // The measured long initial-publication path with no help bodies
        // emits three complete empty raw-DEFLATE streams per language.
        let empty = deflate(&[])?;
        for language in help_languages.values().collect::<BTreeSet<_>>() {
            files.extend(
                protocol::help_search_file_names(language).map(|name| ServiceRow {
                    name,
                    bytes: empty.clone(),
                }),
            );
        }
    }
    Ok(BootstrapPlan {
        schema: physical.schema,
        names: physical.names,
        params,
        files,
        created_tables: physical.tables,
        initial_rows: physical.initial_rows,
        existing_initial_rows,
        asset_rows,
        preserved_platform_state,
    })
}

/// The same copy-ready framing for initial and subsequent module publication.
/// Protected text remains bytes; this does not require readable UTF-8 BSL.
pub fn validate_module_payload(blob: &[u8]) -> Result<()> {
    let container = ibcmd_restructure::configuration_service::inflate_complete_row(blob)
        .context("module is not complete raw DEFLATE")?;
    if ibcmd_module_blob::unpack_plain_text_module_body(blob).is_none() {
        ibcmd_module_blob::unpack_module_container_text(&container)
            .context("module has invalid container framing")?;
    }
    Ok(())
}

/// Resolve language codes from declared configuration descriptors using the
/// same native reader as first publication. Callers need only load languages.
pub fn help_search_language_codes(
    root: &ibcmd_metadata_model::metadata_model::root::export::ConfigurationServiceFacts,
    profile: BootstrapProfile,
    load: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<BTreeSet<String>> {
    Ok(configuration_language_codes(root, profile, load)?
        .into_values()
        .collect())
}

pub fn configuration_language_codes(
    root: &ibcmd_metadata_model::metadata_model::root::export::ConfigurationServiceFacts,
    profile: BootstrapProfile,
    mut load: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<BTreeMap<String, String>> {
    let context = profile.context(root.compatibility)?;
    let mut codes = BTreeMap::new();
    for (_, identities) in root
        .children
        .iter()
        .filter(|(kind, _)| kind == LANGUAGE_KIND)
    {
        for identity in identities {
            let (_, code) = decoded_header(LANGUAGE_KIND, &load(identity)?, &context)?;
            ensure!(
                codes
                    .insert(
                        identity.clone(),
                        code.context("declared Language has no code")?
                    )
                    .is_none(),
                "duplicate language descriptor identity"
            );
        }
    }
    Ok(codes)
}

fn decoded_header(
    kind: &str,
    blob: &[u8],
    context: &ExportContext,
) -> Result<(Header, Option<String>)> {
    let tree = parse_row(&row_bytes(blob))?;
    let object = decode_object(kind, &tree, context)?;
    // The export DOM stores escaped XML text. Parse the shared writer's
    // document to recover literal names/synonyms, including ampersands and
    // quotes, rather than copying escaped entities into a native cache.
    let document = write_document(&object, &context.version);
    let document = MetadataXml::parse(document.as_bytes())?;
    let object = document.object()?;
    let properties = object
        .child("Properties")
        .context("decoded object has no properties")?;
    let language = if kind == LANGUAGE_KIND {
        Some(
            properties
                .child_text("LanguageCode")
                .filter(|value| !value.is_empty())
                .context("decoded language has no code")?
                .to_owned(),
        )
    } else {
        None
    };
    Ok((
        restore_projected_header(Header::from_properties(
            object.attr("uuid").context("decoded object has no UUID")?,
            properties,
        )),
        language,
    ))
}

/// The descriptor exporter projects stored CRLF into XML LF. The bootstrap
/// service caches consume stored display text, whereas the descriptor XML
/// compiler consumes the projected text. Restore that spelling only at
/// callers which decode the exported XML; raw descriptor facts need no
/// transformation. The existing native conversion preserves doubled CRLF.
fn restore_projected_localized(mut pairs: Localized) -> Localized {
    for (_, text) in &mut pairs {
        *text = native_text(text);
    }
    pairs
}

fn restore_projected_header(mut header: Header) -> Header {
    header.synonym = restore_projected_localized(header.synonym);
    header
}

fn escaped_synonyms(pairs: Vec<(String, String)>) -> Vec<(String, String)> {
    pairs
        .into_iter()
        .map(|(language, text)| (language, text.replace('"', "\"\"")))
        .collect()
}

fn registry_text(classes: &[String], records: &[NewRecord]) -> Vec<u8> {
    let mut text = format!("\u{feff}{{4,\r\n{{{},{}", classes.len(), classes.join(","));
    text.push_str(&format!("}},\r\n{{{}", records.len()));
    for record in records {
        text.push(',');
        text.push_str(&record.render("\r\n"));
    }
    text.push_str("}\r\n}");
    text.into_bytes()
}
