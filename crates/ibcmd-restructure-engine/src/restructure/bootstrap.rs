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
mod calculation_charts;
mod calculation_registers;
mod characteristic_charts;
mod command_groups;
mod common_commands;
mod constants;
mod declared_separation;
mod document_journals;
mod enumerations;
mod exchange_plan;
mod existing_enum_order;
mod filter_criteria;
mod sequences;
pub use existing_enum_order::{
    EnumOrderProjection, EnumOrderRequest, EnumOrderTransition, EnumOrdinals, EnumValueChange,
    project_existing_enum_order,
};
mod external_sources;
mod forms;
mod functional_options;
mod generated_types;
mod information_registers;
mod nested_external_sources;
mod nonpersistent;
mod owned_forms;
mod physical;
mod registry_only;
mod resources;
mod roles;
mod scheduled_jobs;
mod seeds;
mod service_tables;
mod subscriptions;
mod subsystems;
mod type_dependencies;
mod websocket_clients;

pub use declared_separation::{DeclaredSeparator, MissingSeparationPhysicalLifecycle};

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, bail, ensure};
use ibcmd_compiler_families::compiler::bodies::rights::initial::Layout as RoleLayout;
use ibcmd_compiler_families::compiler::bodies::style::Layout as StyleLayout;
use ibcmd_compiler_families::compiler::families::assets::{
    SourceAssetCodec, SourceAssetRegistry, SourceAssetRole,
};
use ibcmd_metadata_model::metadata_model::{
    bodies_flowchart::GraphicalLayout,
    brace::{Brace, NIL_UUID},
    common::Header,
    export::{ExportContext, NameIndex, decode_object, object_names, write_document},
    objects::parts::Compat,
    root::export::{configuration_section_ids, configuration_service_facts, stored_shape},
    xml::MetadataXml,
};
use ibcmd_restructure::service_cache::{
    self as protocol, CATALOG_KIND, COMMON_FORM_KIND, COMMON_MODULE_KIND, COMMON_PICTURE_KIND,
    COMMON_TEMPLATE_KIND, DOCUMENT_KIND, ENUM_KIND, ENUM_VALUE_KIND, LANGUAGE_KIND,
    command_service_cache::COMMON_COMMAND_KIND, configuration_rows,
    subsystem_service_cache::SUBSYSTEM_KIND,
};
use uuid::Uuid;

use crate::restructure::caches::{
    facts::localized_pairs,
    members::Members,
    registry::{initial_class, initial_object_records},
    root::{collections, kind_of_class},
};
use crate::restructure::names::{DbNames, deflate};
use crate::restructure::schema::{DbSchema, PhysicalTable};
use crate::si::NewRecord;
use ibcmd_restructure::brace::parse_row_strict;
use ibcmd_restructure::schema::external_data_source_layout as external_layout;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootstrapProfile {
    Platform83,
    Platform85,
    Platform854,
}

impl BootstrapProfile {
    /// Both combined writer sets carry this additional language inventory.
    /// The single-language datasets use the same compatibility boundary.
    const SQL_SERVER_EXCHANGE_LANGUAGES: [&'static str; 2] = ["en", "ru"];

    fn supports_sql_server_exchange(self, compatibility: u32, codes: &BTreeSet<String>) -> bool {
        compatibility == self.version_and_newest().1
            && (codes.len() == 1
                || codes
                    .iter()
                    .map(String::as_str)
                    .eq(Self::SQL_SERVER_EXCHANGE_LANGUAGES))
    }

    fn version_and_newest(self) -> (&'static str, u32) {
        match self {
            Self::Platform83 => ("2.20", 80327),
            Self::Platform85 => ("2.21", 80501),
            Self::Platform854 => ("2.22", 80504),
        }
    }

    fn context(self, compatibility: u32) -> Result<ExportContext> {
        let (version, newest) = self.version_and_newest();
        ensure!(
            compatibility <= newest,
            "configuration compatibility {compatibility} is newer than selected platform {newest}"
        );
        let (major, minor, patch) =
            ibcmd_restructure::configuration_service::CompatibilityMode::from_stored(
                compatibility,
            )?
            .components();
        let compat = Compat(major, minor, patch);
        Ok(ExportContext {
            names: NameIndex::default(),
            version: version.into(),
            compat,
        })
    }
}

fn supported_descriptor_kind(kind: &str) -> bool {
    matches!(
        kind,
        LANGUAGE_KIND
            | COMMON_MODULE_KIND
            | CATALOG_KIND
            | DOCUMENT_KIND
            | ENUM_KIND
            | COMMON_PICTURE_KIND
            | COMMON_TEMPLATE_KIND
    ) || registry_only::admitted(kind)
        || kind == exchange_plan::KIND
}

/// A retained copy uses the target XML dialect for its descriptor. A
/// verified compatible V76 root can independently bind the physical body.
pub struct RetainedTemplates {
    context: ExportContext,
    layout: GraphicalLayout,
}

impl RetainedTemplates {
    pub fn new(profile: BootstrapProfile, compatibility: u32) -> Result<Self> {
        let context = profile.context(compatibility)?;
        Ok(Self {
            layout: GraphicalLayout::for_target(&context),
            context,
        })
    }

    /// Only for an identical reimport with an unchanged root descriptor.
    /// Re-establish the same root projection as initial publication before
    /// accepting a retained 8.5 graphical schema on the 8.3.27 target.
    pub fn bind_reimport_root(
        mut self,
        root: &Brace,
        descriptors: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Self> {
        let facts = configuration_service_facts(root)?;
        let writer =
            registry_only::descriptor_writer(&self.context, stored_shape(root)?, &facts.children);
        if writer == self.context.version {
            return Ok(self);
        }
        ensure!(
            facts.compatibility == BootstrapProfile::Platform83.version_and_newest().1
                && writer == BootstrapProfile::Platform85.version_and_newest().0,
            "unverified retained template writer"
        );
        self.context
            .names
            .add(&object_names("Configuration", root)?);
        let mut identities = BTreeSet::from([
            wire_uuid(&facts.uuid)?,
            wire_uuid(&facts.module_group_uuid)?,
        ]);
        for section in configuration_section_ids(root)? {
            identities.insert(wire_uuid(&section)?);
        }
        for (kind, ids) in &facts.children {
            for id in ids {
                ensure!(
                    identities.insert(wire_uuid(id)?),
                    "duplicate retained metadata identity"
                );
                let descriptor = descriptors.get(id).context("missing retained descriptor")?;
                let names = object_names(kind, &parse_row_strict(descriptor)?)?;
                ensure!(names.uuid == *id, "retained descriptor identity differs");
                self.context.names.add(&names);
            }
        }
        self.context.names.validate_unique_logical_names()?;
        decode_object("Configuration", root, &self.context)
            .context("invalid retained configuration projection")?;
        self.layout = GraphicalLayout::Through85;
        Ok(self)
    }

    fn decode(&self, owner: &str, descriptor: &[u8]) -> Result<resources::Body> {
        let (header, body) =
            resources::decode(COMMON_TEMPLATE_KIND, descriptor, &self.context, self.layout)?;
        ensure!(
            header.uuid == owner && !Uuid::parse_str(owner)?.is_nil(),
            "retained CommonTemplate descriptor identity differs"
        );
        Ok(body)
    }

    pub fn validate_copy(
        &self,
        owner: &str,
        descriptor: &[u8],
        suffix: &str,
        bytes: &[u8],
    ) -> Result<()> {
        let body = self.decode(owner, descriptor)?;
        resources::validate(COMMON_TEMPLATE_KIND, body, suffix, bytes)
    }
}

/// A byte-identical complete reimport still requires typed validation.
/// The caller proves the retained owner, body, versions and physical parts
/// are unchanged. No edit is admitted by this check.
pub fn validate_retained_template_copy(
    profile: BootstrapProfile,
    compatibility: u32,
    owner: &str,
    descriptor: &[u8],
    suffix: &str,
    bytes: &[u8],
) -> Result<()> {
    RetainedTemplates::new(profile, compatibility)?.validate_copy(owner, descriptor, suffix, bytes)
}

/// The shared measured decoder for an already retained ordinary scalar
/// CommonTemplate descriptor. Callers must independently bind the root's
/// owner graph and the exact old/effective descriptor preimages.
pub fn retained_scalar_template_kind(
    profile: BootstrapProfile,
    compatibility: u32,
    owner: &str,
    descriptor: &[u8],
) -> Result<protocol::ScalarTemplateKind> {
    let body = RetainedTemplates::new(profile, compatibility)?.decode(owner, descriptor)?;
    let resources::Body::Template(kind) = body else {
        bail!("retained descriptor is not a scalar template");
    };
    Ok(kind)
}

/// Verify the complete prior/new measured scalar wire, using exactly the
/// first-publication codec (including the zero-byte binary envelope).
pub fn validate_retained_scalar_template_body(
    kind: protocol::ScalarTemplateKind,
    suffix: &str,
    blob: &[u8],
) -> Result<()> {
    resources::validate(
        COMMON_TEMPLATE_KIND,
        resources::Body::Template(kind),
        suffix,
        blob,
    )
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

pub use external_sources::{decode_eds_owner_vector, encode_eds_owner_vector};
pub use nested_external_sources::{
    ExistingEdsFieldInput, ExistingEdsFieldPlan, ExistingEdsTableEdit, ExistingEdsTableSource,
    prepare_existing_eds_table_source, project_existing_eds_field,
};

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
    /// Configuration-generated typed records for the exact created tables.
    pub initial_rows: Vec<ibcmd_restructure::initial::InitialTableRows>,
    /// Empty preimage required. These core tables are never created or replaced.
    pub existing_initial_rows: Vec<ibcmd_restructure::initial::InitialTableRows>,
    /// Declared assets whose bytes the apply moves unchanged, including
    /// protected modules and Help bodies used to build service indexes.
    pub asset_rows: Vec<String>,
    /// Limits of derived services for the backend publication report.
    pub warnings: Vec<String>,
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
    plan_with(input, options, NestedExternalSources::Disabled, None, None)
}

/// The storage engine determines how each new row acquires its version.
/// This does not imply support for exchange or nested external sources.
#[derive(Clone, Copy)]
pub enum RowVersionBackend {
    File,
    SqlServer,
    Postgres,
}

pub fn plan_for_backend(
    input: &BootstrapInput,
    options: &BootstrapOptions,
    backend: RowVersionBackend,
) -> Result<BootstrapPlan> {
    plan_with(
        input,
        options,
        NestedExternalSources::Disabled,
        None,
        Some(backend),
    )
}

/// Plan first PostgreSQL publication with the measured external-source layouts.
/// The executor owns the empty physical preimage and exact target build.
pub fn plan_postgres_first(
    input: &BootstrapInput,
    options: &BootstrapOptions,
) -> Result<BootstrapPlan> {
    plan_with(
        input,
        options,
        NestedExternalSources::Initial,
        None,
        Some(RowVersionBackend::Postgres),
    )
}

pub use exchange_plan::{DISTRIBUTED_REGISTER_KIND, Seed as ExchangeSeed};

/// First publication with an exact exchange-capable target. The structural
/// build controls the independent nested external-source contract.
pub fn plan_with_exchange(
    input: &BootstrapInput,
    options: &BootstrapOptions,
    seed: ExchangeSeed,
    nested_sources: bool,
) -> Result<BootstrapPlan> {
    let scope = if nested_sources {
        NestedExternalSources::Initial
    } else {
        NestedExternalSources::Disabled
    };
    plan_with(input, options, scope, Some(seed), None)
}

/// First File publication with the measured exchange seed and nested source layouts.
/// The File executor requires an exact build before entering this planner.
pub fn plan_file_exchange(
    input: &BootstrapInput,
    options: &BootstrapOptions,
    clock: ibcmd_restructure::initial::InitialDateTime,
) -> Result<BootstrapPlan> {
    plan_with(
        input,
        options,
        NestedExternalSources::Initial,
        Some(exchange_plan::Seed::File(clock)),
        None,
    )
}

/// Plan first SQL Server publication on an exact build, including exchange and nested sources.
pub fn plan_mssql_exchange(
    input: &BootstrapInput,
    options: &BootstrapOptions,
    clock: ibcmd_restructure::initial::InitialDateTime,
) -> Result<BootstrapPlan> {
    plan_with(
        input,
        options,
        NestedExternalSources::Initial,
        Some(exchange_plan::Seed::SqlServer(clock)),
        None,
    )
}

/// Reconstruct the complete known external-source service graph for held
/// PostgreSQL recovery. The caller must bind the resulting schema and every
/// registry row to the retained prospective records before publication.
pub fn plan_postgres_recovery(
    input: &BootstrapInput,
    options: &BootstrapOptions,
) -> Result<BootstrapPlan> {
    plan_with(
        input,
        options,
        NestedExternalSources::RetainedRecovery,
        None,
        Some(RowVersionBackend::Postgres),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NestedExternalSources {
    Disabled,
    Initial,
    RetainedRecovery,
}

fn plan_with(
    input: &BootstrapInput,
    options: &BootstrapOptions,
    external_source_scope: NestedExternalSources,
    exchange_seed: Option<exchange_plan::Seed>,
    backend: Option<RowVersionBackend>,
) -> Result<BootstrapPlan> {
    let backend = exchange_seed
        .map(|seed| match seed {
            exchange_plan::Seed::File(_) => RowVersionBackend::File,
            exchange_plan::Seed::SqlServer(_) => RowVersionBackend::SqlServer,
            exchange_plan::Seed::Postgres(_) => RowVersionBackend::Postgres,
        })
        .or(backend);
    ensure!(
        input.active_rows.is_empty(),
        "bootstrap requires an empty Config"
    );
    let staged = normalized("ConfigSave", &input.staged_rows)?;
    let params = normalized("Params", &input.params)?;
    let existing_files = normalized("Files", &input.files)?;
    let schema = DbSchema::parse_strict(&input.schema)?;
    let initial_count = schema.len();
    let schema_names = validate_schema_census(&schema)?;
    let names = DbNames::parse_strict(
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
    let file_854 = options.profile == BootstrapProfile::Platform854
        && matches!(backend, Some(RowVersionBackend::File));
    if options.profile == BootstrapProfile::Platform854 {
        ensure!(
            file_854 && schema.generation().is_some(),
            "8.5.4 requires a verified initial file schema with generation"
        );
    }
    if schema.generation().is_some() {
        const CORE_SCHEMA: &[u8] =
            include_bytes!("../../../../docs/apply/evidence/native-create-8.5.4/DBSchema.txt");
        const CORE_NAMES: &[u8] =
            include_bytes!("../../../../docs/apply/evidence/native-create-8.5.4/DBNames.txt");
        let known_seed =
            input.schema.as_slice() == CORE_SCHEMA && names.to_text().as_slice() == CORE_NAMES;
        ensure!(
            file_854 && known_seed,
            "unexpected extended initial storage layout"
        );
    }
    let mut name_kinds = BTreeSet::new();
    let mut name_numbers = BTreeSet::new();
    ensure!(
        names.entries.iter().all(|entry| !entry.kind.is_empty()
            && entry.number > 0
            && entry.number <= names.max
            && name_kinds.insert(entry.kind.to_ascii_lowercase())
            && name_numbers.insert(entry.number)),
        "initial DBNames contains duplicate or out-of-range core names"
    );
    if let Some(version) = params.get(&protocol::DB_NAMES_VERSION.to_ascii_lowercase()) {
        parse_row_strict(version).context("invalid DBNamesVersion framing")?;
        wire_uuid(&crate::restructure::names::parse_version(version)?)?;
    }
    ensure!(
        !params.keys().any(|name| name.ends_with(protocol::SI_SUFFIX)
            || name.eq_ignore_ascii_case(protocol::SI_VERSIONS)
            || name.starts_with(&protocol::DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase())
            || name.starts_with(&protocol::DB_NAMES_EXTENSION_VERSION_PREFIX.to_ascii_lowercase())),
        "bootstrap found existing service information or extensions"
    );
    ensure!(
        !existing_files.contains_key(&protocol::MOBILE_VERSIONS.to_ascii_lowercase()),
        "bootstrap found an existing mobile generation"
    );
    ensure!(
        !existing_files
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
    let root_envelope = parse_root_plain(&inflate_complete_row(staged[configuration_rows::ROOT])?)?;
    ensure!(
        root_envelope.is_unsigned(),
        "signed root is outside the admitted ordinary first-configuration scope"
    );
    let uuid = root_envelope.configuration_uuid;
    let descriptor = staged
        .get(&uuid)
        .context("first application needs the root configuration descriptor")?;
    let root = parse_row_strict(&inflate_complete_row(descriptor)?)?;
    let root_facts = configuration_service_facts(&root)?;
    ensure!(
        uuid == root_facts.uuid,
        "root and configuration descriptor identities differ"
    );
    let mut context = options.profile.context(root_facts.compatibility)?;
    context.names.add(&object_names("Configuration", &root)?);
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
    let has_external_sources = root_facts
        .children
        .iter()
        .any(|(kind, objects)| kind == external_layout::KIND && !objects.is_empty());
    if has_external_sources {
        let (_, measured_compatibility) = options.profile.version_and_newest();
        ensure!(
            root_facts.compatibility == measured_compatibility,
            "unmeasured external source compatibility {} on {:?}",
            root_facts.compatibility,
            options.profile
        );
        // A build-bound first publication can compose empty EDS owners with
        // the families verified below. An exchange seed also binds the target
        // on builds without nested-source support. Retained reconstruction
        // and the generic planner still require the original narrow cohort.
        let fresh_target = match external_source_scope {
            NestedExternalSources::Initial => true,
            NestedExternalSources::Disabled => exchange_seed.is_some(),
            NestedExternalSources::RetainedRecovery => false,
        };
        let measured_cohort = root_facts.children.iter().all(|(kind, objects)| {
            objects.is_empty()
                || matches!(
                    kind.as_str(),
                    LANGUAGE_KIND
                        | COMMON_MODULE_KIND
                        | CATALOG_KIND
                        | DOCUMENT_KIND
                        | external_layout::KIND
                )
        });
        ensure!(
            fresh_target || measured_cohort,
            "external source first publication has an unmeasured metadata cohort"
        );
        ensure!(
            !names.entries.iter().any(|entry| entry
                .kind
                .eq_ignore_ascii_case(external_layout::PARAMETERS_TABLE_KIND))
                && !schema_names
                    .contains(&external_layout::PARAMETERS_TABLE_KIND.to_ascii_lowercase()),
            "bootstrap found an existing external parameter relation"
        );
    }
    if matches!(exchange_seed, Some(exchange_plan::Seed::SqlServer(_)))
        && root_facts
            .children
            .iter()
            .any(|(kind, objects)| kind == exchange_plan::KIND && !objects.is_empty())
    {
        // Bind codes to the staged descriptors, regardless of names or declaration order.
        let codes = help_search_language_codes(&root_facts, options.profile, |id| {
            staged
                .get(id)
                .copied()
                .cloned()
                .context("missing ExchangePlan language descriptor")
        })?;
        ensure!(
            options
                .profile
                .supports_sql_server_exchange(root_facts.compatibility, &codes),
            "first SQL Server ExchangePlan requires a measured language set and compatibility"
        );
    }
    let declared = declared_separation::inspect(&root_facts, &staged)?;
    if !declared.is_empty() {
        return Err(MissingSeparationPhysicalLifecycle {
            declarations: declared,
        }
        .into());
    }
    let mut identities =
        BTreeSet::from([wire_uuid(&uuid)?, wire_uuid(&root_facts.module_group_uuid)?]);
    // These contained objects reserve identities even without external sources.
    for section in configuration_section_ids(&root)? {
        identities.insert(wire_uuid(&section)?);
    }
    let mut owned_forms = owned_forms::InitialOwnedForms::default();
    let mut physical_commands = command_groups::PhysicalCommands::default();
    let mut has_commands = false;
    let legacy =
        root_facts.compatibility == ibcmd_metadata_model::metadata_model::root::VERSION_8_1_PACKED;
    ensure!(
        !(legacy && file_854),
        "Несоответствие режима совместимости информационной базы. Для изменения режима совместимости используйте платформу 1С:Предприятие версии 8.2 или 8.3."
    );
    let file_854_compat_8327 = file_854 && root_facts.compatibility == 80327;
    // The 80501 measurement covers the base schema, without the special
    // 80327 catalog, spreadsheet or predefined account cases.
    let file_854_compat_8501 = file_854 && root_facts.compatibility == 80501;
    let mut qualified_names = BTreeSet::new();
    let mut processor_attributes = BTreeMap::new();
    let mut staged_external_graphs = BTreeMap::new();
    for (kind, objects) in &root_facts.children {
        let supported_kind = supported_descriptor_kind(kind)
            && (kind != exchange_plan::KIND || exchange_seed.is_some());
        ensure!(
            supported_kind,
            "first-application schema/service generation for {kind} is not implemented"
        );
        for object in objects {
            let blob = staged
                .get(object)
                .with_context(|| format!("ConfigSave has no {kind} descriptor {object}"))?;
            let row = inflate_complete_row(blob)?;
            let tree = parse_row_strict(&row)?;
            if kind == exchange_plan::KIND {
                let this_node = exchange_plan::validate_wire(&tree)?;
                ensure!(
                    identities.insert(this_node),
                    "ExchangePlan ThisNode aliases another metadata identity"
                );
            }
            let mut names = object_names(kind, &tree)?;
            ensure!(
                names.uuid == *object,
                "{kind} descriptor identity {} differs from staged row {object}",
                names.uuid
            );
            ensure!(
                identities.insert(wire_uuid(object)?),
                "duplicate initial metadata identity"
            );
            ensure!(
                qualified_names.insert(names.full_name.to_lowercase()),
                "duplicate qualified metadata name {}",
                names.full_name
            );
            let forms = if kind == document_journals::KIND {
                ibcmd_metadata_model::metadata_model::registers::journal_initial_forms(&tree)?
            } else if matches!(kind.as_str(), CATALOG_KIND | DOCUMENT_KIND)
                || nonpersistent::admitted(kind)
                || business_task::admitted(kind)
            {
                let layout = ibcmd_restructure::descriptor::layout(kind)
                    .context("missing reference descriptor layout")?;
                let modern = context.compat.for_descriptor(kind) >= Compat(8, 3, 27);
                if command_groups::physical_owner(kind) {
                    layout.initial_reference_forms(&tree, modern)?
                } else {
                    layout.initial_members_and_forms(&tree, modern)?
                }
            } else {
                None
            };
            if let Some(forms) = forms {
                ensure!(
                    !file_854_compat_8501 || kind != CATALOG_KIND || forms.ids.is_empty(),
                    "Для применения форм справочника в режиме 80501 используйте штатный ibcmd 8.5.4."
                );
                for id in &forms.ids {
                    ensure!(
                        identities.insert(wire_uuid(id)?),
                        "owned Form has more than one metadata owner"
                    );
                }
                owned_forms.bind_owner(
                    object,
                    &names.full_name,
                    forms,
                    (legacy || file_854_compat_8327) && kind == CATALOG_KIND,
                    &staged,
                    &mut context,
                )?;
            }
            if matches!(
                kind.as_str(),
                CATALOG_KIND
                    | DOCUMENT_KIND
                    | protocol::DATA_PROCESSOR_KIND
                    | ibcmd_restructure::schema::business_task_layout::BUSINESS_PROCESS
            ) {
                let members = Members::parse(kind, &tree)?;
                // Independent schema-backed names and cache-model readers
                // must describe exactly the same inline ownership graph.
                let mut declared = Vec::new();
                let mut declare =
                    |name: String, id: String, ids: &mut BTreeSet<Uuid>| -> Result<()> {
                        ensure!(
                            ids.insert(wire_uuid(&id)?),
                            "duplicate initial metadata identity"
                        );
                        ensure!(
                            qualified_names.insert(name.to_lowercase()),
                            "duplicate qualified metadata name {name}"
                        );
                        declared.push((name, id));
                        Ok(())
                    };
                // The registry identifies a processor's direct attributes by (parent, UUID).
                // Sections, their columns and physical attributes remain globally unique.
                let mut local_attributes = BTreeSet::new();
                let attribute_ids = if kind == protocol::DATA_PROCESSOR_KIND {
                    &mut local_attributes
                } else {
                    &mut identities
                };
                for attribute in &members.attributes {
                    declare(
                        format!("{}.Attribute.{}", names.full_name, attribute.name),
                        attribute.uuid.clone(),
                        attribute_ids,
                    )?;
                }
                for section in &members.sections {
                    let qualified = format!("{}.TabularSection.{}", names.full_name, section.name);
                    declare(qualified.clone(), section.uuid.clone(), &mut identities)?;
                    for attribute in &section.attributes {
                        declare(
                            format!("{qualified}.Attribute.{}", attribute.name),
                            attribute.uuid.clone(),
                            &mut identities,
                        )?;
                    }
                }
                let commands = if matches!(
                    kind.as_str(),
                    protocol::DATA_PROCESSOR_KIND
                        | ibcmd_restructure::schema::business_task_layout::BUSINESS_PROCESS
                ) {
                    // initial_members_and_forms already rejects commands for these owners.
                    &[][..]
                } else {
                    ibcmd_restructure::descriptor::layout(kind)
                        .context("missing reference descriptor layout")?
                        .owner_commands(&tree)?
                        .1
                };
                if !commands.is_empty() {
                    has_commands = true;
                    let prefix = format!("{}.{}.", names.full_name, protocol::COMMAND_KIND);
                    let mut count = 0;
                    for (name, id) in &names.children {
                        if name.starts_with(&prefix) {
                            declare(name.clone(), wire_uuid(id)?.to_string(), &mut identities)?;
                            count += 1;
                        }
                    }
                    ensure!(count == commands.len(), "command ownership census differs");
                }
                let mut indexed = names.children.clone();
                for (_, id) in &mut indexed {
                    *id = wire_uuid(id)?.to_string();
                }
                declared.sort();
                indexed.sort();
                ensure!(
                    declared == indexed,
                    "inline metadata ownership census differs"
                );
                // NameIndex can resolve only a bare UUID. Delay those bindings
                // until all processors are known, keeping both registry records.
                if !local_attributes.is_empty() {
                    for (name, id) in std::mem::take(&mut names.children) {
                        let uuid = wire_uuid(&id)?;
                        if local_attributes.contains(&uuid) {
                            processor_attributes
                                .entry(uuid)
                                .and_modify(|binding| *binding = None)
                                .or_insert(Some(name));
                        } else {
                            names.children.push((name, id));
                        }
                    }
                }
            } else if kind == ENUM_KIND {
                let declared = enumerations::declared(&tree, &context)?;
                let facts = crate::restructure::caches::facts::ObjectFacts::parse(kind, &tree)?;
                crate::restructure::caches::plan::enum_type_slots(&facts)?;
                ensure!(
                    facts.generated.len() == names.types.len(),
                    "enumeration generated identity census differs"
                );
                for (fact, indexed) in facts.generated.iter().zip(&names.types) {
                    ensure!(
                        fact.category == indexed.category
                            && wire_uuid(&fact.type_id)? == wire_uuid(&indexed.type_id)?
                            && wire_uuid(&fact.value_id)? == wire_uuid(&indexed.value_id)?,
                        "enumeration generated identity differs from metadata index"
                    );
                }
                ensure!(
                    declared.values.len() == names.children.len(),
                    "enumeration value ownership census differs"
                );
                for (value, (name, id)) in declared.values.iter().zip(&names.children) {
                    ensure!(
                        *name == format!("{}.{ENUM_VALUE_KIND}.{}", names.full_name, value.name)
                            && wire_uuid(id)? == wire_uuid(value.uuid)?,
                        "enumeration value declaration differs from metadata index"
                    );
                    ensure!(
                        identities.insert(wire_uuid(value.uuid)?),
                        "duplicate initial metadata identity"
                    );
                    ensure!(
                        qualified_names.insert(name.to_lowercase()),
                        "duplicate qualified metadata name {name}"
                    );
                }
            } else if kind == information_registers::KIND
                || kind == accumulation_registers::KIND
                || business_task::admitted(kind)
                || kind == accounting_registers::KIND
                || kind == sequences::KIND
            {
                // The closed family decoder independently verifies the exact
                // member census; bind every member in the global identity graph.
                for (name, id) in &names.children {
                    ensure!(
                        identities.insert(wire_uuid(id)?),
                        "duplicate initial metadata identity"
                    );
                    ensure!(
                        qualified_names.insert(name.to_lowercase()),
                        "duplicate qualified metadata name {name}"
                    );
                }
            } else if kind == external_layout::KIND {
                if external_source_scope != NestedExternalSources::Disabled
                    && let Some(graph) = nested_external_sources::index_staged_graph(
                        external_source_scope,
                        &row,
                        &names,
                        &staged,
                        &mut identities,
                        &mut qualified_names,
                        &mut context.names,
                    )?
                {
                    ensure!(
                        staged_external_graphs
                            .insert(object.clone(), graph)
                            .is_none(),
                        "duplicate staged external-source graph"
                    );
                }
            } else if kind == SUBSYSTEM_KIND {
                ensure!(
                    names.children.is_empty(),
                    "nested metadata is outside the first-application scope"
                );
                let full_name = names.full_name.clone();
                context.names.add(&names);
                subsystems::index_nested(
                    &tree,
                    &full_name,
                    &staged,
                    &mut identities,
                    &mut qualified_names,
                    &mut context.names,
                    0,
                )?;
                continue;
            } else {
                ensure!(
                    names.children.is_empty(),
                    "nested metadata is outside the first-application scope"
                );
            }
            for generated in &names.types {
                for id in [&generated.type_id, &generated.value_id] {
                    ensure!(
                        identities.insert(wire_uuid(id)?),
                        "generated type identity aliases another metadata identity"
                    );
                }
            }
            context.names.add(&names);
        }
    }
    // Reserve every distinct processor attribute against all other metadata,
    // including owners visited before or after its processor.
    let mut shared_processor_attributes = BTreeSet::new();
    for (id, binding) in processor_attributes {
        ensure!(identities.insert(id), "duplicate initial metadata identity");
        if let Some(name) = binding {
            context.names.add_named_child(name, id.to_string());
        } else {
            shared_processor_attributes.insert(id);
        }
    }
    if !staged_external_graphs.is_empty() {
        if external_source_scope == NestedExternalSources::RetainedRecovery {
            ensure!(
                root_facts
                    .children
                    .iter()
                    .any(|(kind, owners)| kind == external_layout::KIND && owners.len() == 1),
                "unmeasured retained external-source owner census"
            );
        }
        if external_source_scope == NestedExternalSources::Initial {
            let standalone = root_facts.children.iter().all(|(kind, objects)| {
                objects.is_empty() || matches!(kind.as_str(), LANGUAGE_KIND | external_layout::KIND)
            });
            let has_one_language = root_facts
                .children
                .iter()
                .any(|(kind, objects)| kind == LANGUAGE_KIND && objects.len() == 1);
            ensure!(
                standalone && has_one_language,
                "first nested external source requires the measured standalone cohort"
            );
        }
    }
    context.names.validate_unique_logical_names()?;
    decode_object("Configuration", &root, &context)
        .context("invalid initial configuration descriptor")?;
    let mut records = vec![NewRecord {
        uuid: uuid.clone(),
        parent: NIL_UUID.to_owned(),
        kind: 0,
        name: root_facts.name,
        synonyms: escaped_synonyms(localized_pairs(&root_facts.synonym)?),
        flags: (u8::from(root_facts.include_help_in_contents), 0),
    }];
    let mut classes = vec![seeds::CONFIGURATION_CLASS.to_owned()];
    let registry_only::VerifiedGraph {
        headers: mut registry_only_headers,
        graphical_layout,
    } = registry_only::verify(
        &root,
        &root_facts.children,
        &staged,
        &staged_external_graphs,
        &context,
        &owned_forms,
        has_commands.then_some(&mut physical_commands),
    )?;
    let existing_initial_rows = websocket_clients::records(
        &root_facts.children,
        &staged,
        &schema,
        options.mobile_generation,
    )?;
    let mut generated_owners = Vec::new();
    let mut external_owners = Vec::new();
    let mut external_graphs = Vec::new();
    let mut constants = Vec::new();
    let mut functional_options = Vec::new();
    let mut physical_objects = Vec::new();
    let mut common_resources = BTreeMap::new();
    let mut enumerations = Vec::new();
    let mut exchange_plans = Vec::new();
    let mut information_registers = Vec::new();
    let mut accumulation_registers = Vec::new();
    let mut account_charts = Vec::new();
    let mut calculation_registers = Vec::new();
    let mut accounting_registers = Vec::new();
    let mut filters = Vec::new();
    let mut sequences = Vec::new();
    let mut journals = Vec::new();
    let mut characteristic_charts = Vec::new();
    let mut calculation_charts = Vec::new();
    let mut business_task_owners = Vec::new();
    let mut command_groups = Vec::new();
    let mut common_commands = Vec::new();
    let mut plain_owners = Vec::new();
    let mut common_forms = Vec::new();
    let mut all_subsystems = Vec::new();
    let mut scheduled_jobs = Vec::new();
    let mut descriptors = BTreeSet::from([uuid.clone()]);
    let mut kinds = BTreeMap::from([(
        root_facts.module_group_uuid.clone(),
        "Configuration".to_owned(),
    )]);
    for id in owned_forms.ids() {
        descriptors.insert(id.to_owned());
        kinds.insert(id.to_owned(), protocol::FORM_KIND.to_owned());
    }
    let class_by_kind = collections(&root)
        .into_iter()
        .map(|collection| {
            let kind = kind_of_class(&collection.class)
                .with_context(|| format!("bootstrap has no metadata class {}", collection.class))?;
            Ok((kind, collection.class))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    for (kind, objects) in root_facts.children {
        for object in objects {
            ensure!(
                descriptors.insert(object.clone()),
                "configuration lists descriptor {object} more than once"
            );
            kinds.insert(object.clone(), kind.clone());
            let blob = staged
                .get(&object)
                .with_context(|| format!("ConfigSave has no {kind} descriptor {object}"))?;
            let mut flags = (0, 0);
            let header = match kind.as_str() {
                LANGUAGE_KIND | COMMON_MODULE_KIND => decoded_header(&kind, blob, &context)?,
                COMMON_PICTURE_KIND | COMMON_TEMPLATE_KIND => {
                    let (header, body) =
                        resources::decode(&kind, blob, &context, graphical_layout)?;
                    if file_854_compat_8501 && matches!(&body, resources::Body::Spreadsheet) {
                        bail!(
                            "Для применения общих макетов с табличными документами в режиме 80501 используйте штатный ibcmd 8.5.4."
                        );
                    }
                    ensure!(
                        common_resources.insert(object.clone(), body).is_none(),
                        "duplicate common resource owner"
                    );
                    header
                }
                kind if registry_only::admitted(kind) => {
                    if kind == SUBSYSTEM_KIND {
                        subsystems::collect_tree(
                            &object,
                            &uuid,
                            &mut registry_only_headers,
                            &mut descriptors,
                            &mut kinds,
                            &mut classes,
                            &mut records,
                            &mut all_subsystems,
                            0,
                        )?;
                        continue;
                    }
                    let verified = registry_only_headers
                        .remove(&object)
                        .context("registry-only owner lacks its verified descriptor")?;
                    if let Some(generated) = verified.generated {
                        generated_owners.try_reserve(1)?;
                        generated_owners.push(generated);
                    }
                    if let Some(external) = verified.external {
                        external_owners.try_reserve(1)?;
                        external_owners.push(external);
                    }
                    if let Some(graph) = verified.external_graph {
                        records.extend(
                            graph.records(
                                &uuid,
                                class_by_kind
                                    .get(kind)
                                    .with_context(|| format!("root has no class for {kind}"))?,
                                &mut classes,
                                &mut descriptors,
                                &mut kinds,
                            )?,
                        );
                        external_graphs.push(graph);
                        continue;
                    }
                    if let Some(owner) = verified.plain_owner {
                        ensure!(owner.facts.uuid == object, "plain owner identity differs");
                        if let Some(members) = &owner.members {
                            records.extend(initial_object_records(
                                &mut classes,
                                kind,
                                &owner.facts,
                                members,
                                &uuid,
                            )?);
                        } else {
                            records.push(
                                crate::restructure::caches::registry::initial_object_header(
                                    &mut classes,
                                    kind,
                                    &owner.facts,
                                    &uuid,
                                )?,
                            );
                        }
                        records.extend(owned_forms.records(&object, &mut classes)?);
                        plain_owners.push(owner);
                        continue;
                    }
                    if let Some(form) = verified.common_form {
                        ensure!(form.header.uuid == object, "common form owner differs");
                        flags = (
                            u8::from(form.include_help_in_contents),
                            u8::from(form.use_standard_commands),
                        );
                        common_forms.push(form);
                    }
                    if let Some(constant) = verified.constant {
                        flags.1 = u8::from(constant.use_standard_commands);
                        constants.push(constant);
                    }
                    if let Some(option) = verified.functional_option {
                        functional_options.push(option);
                    }
                    if let Some(job) = verified.scheduled_job {
                        scheduled_jobs.push(job);
                    }
                    if let Some(group) = verified.command_group {
                        command_groups.push(group);
                    }
                    if let Some(command) = verified.common_command {
                        flags.0 = u8::from(command.include_help_in_contents);
                        common_commands.push(command);
                    }
                    if let Some(register) = verified.information_register {
                        ensure!(
                            register.header.uuid == object,
                            "information register identity differs from staged owner"
                        );
                        records.extend(register.records(&mut classes, &uuid)?);
                        information_registers.try_reserve(1)?;
                        information_registers.push(register);
                        continue;
                    }
                    if let Some(register) = verified.accumulation_register {
                        ensure!(
                            register.header.uuid == object,
                            "accumulation register identity differs from staged owner"
                        );
                        records.extend(register.records(&mut classes, &uuid)?);
                        accumulation_registers.try_reserve(1)?;
                        accumulation_registers.push(register);
                        continue;
                    }
                    if let Some(item) = verified.journal {
                        ensure!(
                            item.header.uuid == object,
                            "journal identity differs from staged owner"
                        );
                        records.push(item.record(&mut classes, &uuid)?);
                        records.extend(owned_forms.records(&object, &mut classes)?);
                        journals.push(item);
                        continue;
                    }
                    if let Some(item) = verified.sequence {
                        ensure!(
                            item.header.uuid == object,
                            "sequence identity differs from staged owner"
                        );
                        records.extend(item.records(&mut classes, &uuid)?);
                        sequences.push(item);
                        continue;
                    }
                    if let Some(filter) = verified.filter {
                        flags.1 = u8::from(filter.use_standard_commands);
                        filters.push(filter);
                    }
                    if let Some(item) = verified.accounting_register {
                        ensure!(
                            item.header.uuid == object,
                            "accounting_register identity differs from staged owner"
                        );
                        records.extend(item.records(&mut classes, &uuid)?);
                        accounting_registers.push(item);
                        continue;
                    }
                    if let Some(item) = verified.calculation_register {
                        ensure!(
                            item.header.uuid == object,
                            "calculation_register identity differs from staged owner"
                        );
                        records.push(item.record(&mut classes, &uuid)?);
                        calculation_registers.push(item);
                        continue;
                    }
                    if let Some(chart) = verified.account_chart {
                        ensure!(
                            !file_854_compat_8501 || !chart.has_predefined(),
                            "Для применения предопределённых счетов в режиме 80501 используйте штатный ibcmd 8.5.4."
                        );
                        ensure!(
                            chart.facts.uuid == object,
                            "account chart identity differs from staged owner"
                        );
                        records.push(chart.record(&mut classes, &uuid)?);
                        account_charts.push(chart);
                        continue;
                    }
                    if let Some(chart) = verified.characteristic_chart {
                        ensure!(
                            chart.facts.uuid == object,
                            "characteristic chart identity differs from staged owner"
                        );
                        records.push(chart.record(&mut classes, &uuid)?);
                        characteristic_charts.push(chart);
                        continue;
                    }
                    if let Some(chart) = verified.calculation_chart {
                        ensure!(
                            chart.facts.uuid == object,
                            "calculation chart identity differs from staged owner"
                        );
                        records.push(chart.record(&mut classes, &uuid)?);
                        calculation_charts.push(chart);
                        continue;
                    }
                    if let Some(owner) = verified.business_task {
                        ensure!(
                            owner.header.uuid == object,
                            "process/task identity differs from staged owner"
                        );
                        records.extend(owner.records(&mut classes, &uuid)?);
                        records.extend(owned_forms.records(&object, &mut classes)?);
                        business_task_owners.push(owner);
                        continue;
                    }
                    verified.header
                }
                exchange_plan::KIND => {
                    let exchange = exchange_plan::decode(blob, &context)?;
                    ensure!(
                        exchange.facts.uuid == object,
                        "ExchangePlan identity differs from staged row"
                    );
                    records.push(crate::restructure::caches::registry::initial_object_header(
                        &mut classes,
                        &kind,
                        &exchange.facts,
                        &uuid,
                    )?);
                    exchange_plans.push(exchange);
                    continue;
                }
                ENUM_KIND => {
                    let enumeration = enumerations::decode(blob, &context)?;
                    ensure!(
                        enumeration.facts.uuid == object,
                        "enumeration descriptor identity differs from staged row"
                    );
                    records.extend(
                        enumeration.records(
                            &mut classes,
                            &uuid,
                            class_by_kind
                                .get(kind.as_str())
                                .context("root has no enumeration class")?,
                        )?,
                    );
                    enumerations.push(enumeration);
                    continue;
                }
                CATALOG_KIND | DOCUMENT_KIND => {
                    let tree = parse_row_strict(&inflate_complete_row(blob)?)?;
                    decode_object(&kind, &tree, &context)
                        .with_context(|| format!("invalid {kind} descriptor {object}"))?;
                    let facts =
                        crate::restructure::caches::facts::ObjectFacts::parse(&kind, &tree)?;
                    ensure!(
                        facts.uuid == object,
                        "{kind} descriptor identity differs from staged row {object}"
                    );
                    let mut members = Members::parse(&kind, &tree)?;
                    owned_forms.account_for_physical(&object, &mut members)?;
                    physical_commands.account_for_physical(&kind, &object, &tree, &mut members)?;
                    ensure!(
                        members.others.is_empty(),
                        "nested assets are outside the ordinary first-configuration scope"
                    );
                    records.extend(initial_object_records(
                        &mut classes,
                        &kind,
                        &facts,
                        &members,
                        &uuid,
                    )?);
                    records.extend(owned_forms.records(&object, &mut classes)?);
                    for command in physical_commands.commands(&object) {
                        ensure!(
                            kinds
                                .insert(
                                    command.header.uuid.clone(),
                                    protocol::COMMAND_KIND.to_owned()
                                )
                                .is_none(),
                            "physical command has a competing owner"
                        );
                    }
                    records.extend(physical_commands.records(&object, &mut classes)?);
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
            let index = initial_class(
                &mut classes,
                class_by_kind
                    .get(kind.as_str())
                    .with_context(|| format!("root has no class for {kind}"))?,
            )?;
            records.push(NewRecord {
                uuid: object,
                parent: uuid.clone(),
                kind: index,
                name: header.name,
                synonyms: escaped_synonyms(header.synonym),
                flags,
            });
        }
    }
    ensure!(
        registry_only_headers.is_empty(),
        "unused verified registry-only descriptor"
    );
    business_task::validate_reserved(&business_task_owners, &identities, &classes, &context)?;
    let managed_forms: BTreeSet<_> = common_forms
        .iter()
        .filter(|form| form.is_managed)
        .map(|form| form.header.uuid.as_str())
        .collect();
    let legacy_account_rowversion = account_charts::bind_legacy(
        &mut account_charts,
        root_facts.compatibility,
        file_854_compat_8327,
        &mut identities,
        exchange_seed,
        external_source_scope != NestedExternalSources::Disabled,
    )?;
    for chart in &mut characteristic_charts {
        chart.bind_predefined(&mut identities, backend)?;
    }
    let mut asset_rows = Vec::new();
    let mut help_assets = BTreeSet::new();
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
            if additional_indexes::handles(kind, suffix) {
                additional_indexes::validate(owner, staged[name])
                    .with_context(|| format!("invalid initial additional-index body {name}"))?;
                asset_rows.push(name.clone());
                continue;
            }
            if let Some(body) = common_resources.get(owner) {
                resources::validate(kind, *body, suffix, staged[name])
                    .with_context(|| format!("invalid common resource body {name}"))?;
                asset_rows.push(name.clone());
                continue;
            }
            ensure!(
                kind != ENUM_KIND,
                "initial enumeration assets are not implemented"
            );
            if kind == exchange_plan::KIND {
                ensure!(
                    suffix == exchange_plan::CONTENT_SUFFIX,
                    "initial empty ExchangePlan has an unmeasured asset {name}"
                );
                exchange_plan::validate_content(staged[name])?;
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
            if route.role() == SourceAssetRole::Help
                && route.codec() == SourceAssetCodec::Help
                && matches!(kind.as_str(), CATALOG_KIND | DOCUMENT_KIND)
            {
                // The search planner validates the entire body, including
                // attachments, and accounts for every declared Help asset.
                help_assets.insert(name.clone());
                asset_rows.push(name.clone());
                continue;
            }
            if route.role() == SourceAssetRole::Flowchart && business_task::admitted(kind) {
                ensure!(
                    business_task_owners
                        .iter()
                        .any(|item| item.header.uuid == owner && item.has_flowchart()),
                    "unvalidated business process flowchart asset"
                );
                asset_rows.push(name.clone());
                continue;
            }
            if route.role() == SourceAssetRole::ClientApplicationInterface {
                ensure!(
                    owner == root_facts.module_group_uuid,
                    "client interface has a foreign owner"
                );
                let plain = inflate_complete_row(staged[name])?;
                ibcmd_compiler_families::compiler::bodies::interface_assets::parse_client_application_interface_plaintext(&plain)
                    .with_context(|| format!("invalid client interface {name}"))?;
                asset_rows.push(name.clone());
                continue;
            }
            if kind == protocol::FORM_KIND {
                // Every declared descriptor and required body passed the closed
                // graph verifier. Only the measured body route can be retained.
                ensure!(
                    route.role() == SourceAssetRole::FormModule,
                    "unsupported owned Form asset"
                );
                asset_rows.push(name.clone());
                continue;
            }
            if kind == COMMON_FORM_KIND {
                ensure!(
                    route.role() == SourceAssetRole::FormModule && managed_forms.contains(owner),
                    "initial common form body requires a managed declaration"
                );
                forms::validate_body(staged[name], &context)
                    .with_context(|| format!("invalid form bundle {name}"))?;
                asset_rows.push(name.clone());
                continue;
            }
            if kind == characteristic_charts::KIND && route.role() == SourceAssetRole::Predefined {
                ensure!(
                    characteristic_charts
                        .iter()
                        .any(|c| c.facts.uuid == owner && c.has_predefined()),
                    "unbound predefined characteristic asset"
                );
                asset_rows.push(name.clone());
                continue;
            }
            if kind == account_charts::KIND && route.role() == SourceAssetRole::Predefined {
                // The value tree was proved against its chart and bound to
                // the backend-specific initial row before retaining the asset.
                ensure!(
                    account_charts
                        .iter()
                        .any(|c| c.facts.uuid == owner && c.has_predefined()),
                    "unbound predefined account asset"
                );
                asset_rows.push(name.clone());
                continue;
            }
            if kind == RoleLayout::KIND && route.role() == SourceAssetRole::Rights {
                // Registry verification already bound the retained bytes to
                // the staged descriptors and their declared inline fields.
                asset_rows.push(name.clone());
                continue;
            }
            if kind == SUBSYSTEM_KIND && route.role() == SourceAssetRole::CommandInterface {
                ibcmd_compiler_families::compiler::bodies::command_interface::validate_command_interface_body(
                    staged[name],
                )
                .with_context(|| format!("invalid command interface {name}"))?;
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
                && (kind == COMMON_COMMAND_KIND
                    || (kind == protocol::COMMAND_KIND && physical_commands.contains(owner))));
            ensure!(
                admitted,
                "first-application service generation for asset {name} ({:?}) is not implemented",
                route.role()
            );
            validate_module_payload(staged[name])
                .with_context(|| format!("invalid module {name}"))?;
            asset_rows.push(name.clone());
        }
    }
    let mut service = seeds::cache_rows();
    for record in &records {
        registry_only::validate_identity(
            kinds.get(&record.uuid).map(String::as_str),
            &record.name,
            &record.synonyms,
        )?;
    }
    let registry = registry_text(&classes, &records);
    parse_row_strict(&registry).context("generated initial registry has invalid framing")?;
    crate::si::parse(&registry).context("generated initial registry has invalid record framing")?;
    service.insert(seeds::REGISTRY, registry);
    // Catalogs and Documents precede InformationRegisters in the root's
    // traversal. Preserve that order when joining their verified commands.
    let owned_commands: Vec<_> = physical_objects
        .iter()
        .flat_map(|(_, facts, _)| physical_commands.commands(&facts.uuid))
        .chain(
            information_registers
                .iter()
                .flat_map(|register| &register.commands),
        )
        .collect();
    let command_group_help = command_groups::add(
        &mut service,
        &command_groups,
        &common_commands,
        &owned_commands,
    )?;
    if !all_subsystems.is_empty() {
        service.insert(
            protocol::CACHE_C40AAFD6,
            subsystems::content_cache(&all_subsystems)?,
        );
    }
    let subsystem_help = subsystems::help_entries(&all_subsystems)?;
    let subsystem_explanations = subsystems::explanations(&all_subsystems);
    if !functional_options.is_empty() {
        let mut registered = BTreeMap::new();
        let processor_attribute_class =
            crate::restructure::caches::members::attribute_class(protocol::DATA_PROCESSOR_KIND);
        for (position, record) in records.iter().enumerate() {
            let id = wire_uuid(&record.uuid)?;
            let class = classes
                .get(record.kind)
                .context("unbound registry class")?
                .as_str();
            // Option content carries no owner. Leave both ambiguous records
            // out of the lookup so a direct reference still fails.
            if shared_processor_attributes.contains(&id) {
                ensure!(
                    Some(class) == processor_attribute_class,
                    "duplicate registered metadata identity"
                );
                continue;
            }
            ensure!(
                registered.insert(id, (class, position)).is_none(),
                "duplicate registered metadata identity"
            );
        }
        service.insert(
            protocol::CACHE_CF8B5E0F,
            functional_options::content_cache(&functional_options, &registered)?,
        );
    }
    let original_names_max = names.max;
    let mut physical = physical::build(
        physical::PhysicalInput {
            staged: &staged,
            root: &root,
            root_row: staged[configuration_rows::ROOT],
            enumerations: &enumerations,
            exchange_plans: &exchange_plans,
            exchange_seed,
            scheduled_jobs: &scheduled_jobs,
            publication_identity: wire_uuid(&staged_versions.generation)?,
            constants: &constants,
            functional_options: &functional_options,
            configuration_uuid: &uuid,
            legacy_catalog: legacy,
            spreadsheet_help: if file_854_compat_8327 {
                common_resources
                    .iter()
                    .filter(|(_, body)| matches!(body, resources::Body::Spreadsheet))
                    .map(|(owner, _)| owner.clone())
                    .collect()
            } else {
                Vec::new()
            },
            information_registers: &information_registers,
            accumulation_registers: &accumulation_registers,
            account_charts: &account_charts,
            legacy_account_rowversion,
            calculation_registers: &calculation_registers,
            accounting_registers: &accounting_registers,
            filters: &filters,
            sequences: &sequences,
            journals: &journals,
            characteristic_charts: &characteristic_charts,
            calculation_charts: &calculation_charts,
            business_task: &business_task_owners,
            plain_owners: &plain_owners,
            common_forms: &common_forms,
            owned_forms: &owned_forms,
            physical_commands: &physical_commands,
            owned_form_help: owned_forms.role_entries(
                physical_objects
                    .iter()
                    .map(|(_, facts, _)| facts)
                    .chain(business_task_owners.iter().map(|owner| &owner.facts)),
            )?,
            command_group_help: &command_group_help,
            external_owners: &external_owners,
            external_graphs: &external_graphs,
            subsystem_help: &subsystem_help,
            subsystem_explanations: &subsystem_explanations,
        },
        names,
        schema,
        &mut service,
        generated_owners,
    )?;
    if physical.schema.generation().is_some() {
        // The fixed core inventory was verified byte for byte above.
        // On first publication 8.5.4 enumerates the two outside groups
        // in descending order and appends the allocated application names.
        let core = physical
            .names
            .entries
            .get_mut(..58)
            .context("incomplete core names")?;
        core[..9].reverse();
        core[49..].reverse();
    }
    physical.schema.finish_initial_generation(initial_count)?;
    validate_schema_census(&physical.schema)?;
    if external_source_scope == NestedExternalSources::Initial && !external_graphs.is_empty() {
        let help = physical::order_compact_external_help(&service[protocol::rows::HELP_PROPS])?;
        service.insert(protocol::rows::HELP_PROPS, help);
    }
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
    // Definitions-only first application also reserves the constants
    // singleton name, without allocating a table or changing DBSchema.
    if physical.names.max != original_names_max {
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
    files.extend(external_sources::files(
        &external_owners,
        &staged_versions.generation,
    )?);
    nested_external_sources::apply_owner_states(&mut files, &external_graphs, &physical.names)?;
    let mut warnings = Vec::new();
    if !help_assets.is_empty() {
        let language_codes = declared_help_languages(
            kinds
                .iter()
                .filter_map(|(id, kind)| (kind == LANGUAGE_KIND).then_some(id)),
            &context,
            |identity| Ok(staged[identity].clone()),
        )?;
        files.extend(resources::plan_initial_help_search(
            &existing_files,
            &staged,
            physical_objects.iter().map(|(_, facts, _)| facts),
            &language_codes,
            &root_facts.default_language_uuid,
            &staged_versions,
            help_assets,
        )?);
        warnings
            .push("HelpSearch indexes literal terms without native linguistic expansion.".into());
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
        warnings,
        preserved_platform_state: vec![
            "Params .ui licensing records",
            "Params.ibparams.inf and locale.inf instance identities",
            "_DbCopiesInfoBaseUse platform host descriptions",
        ],
    })
}

fn wire_uuid(value: &str) -> Result<Uuid> {
    ensure!(
        crate::text::is_uuid_text(value),
        "invalid metadata UUID spelling"
    );
    let uuid = Uuid::parse_str(value)?;
    ensure!(!uuid.is_nil(), "nil initial metadata identity");
    Ok(uuid)
}

fn validate_schema_census(schema: &DbSchema) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for position in 0..schema.len() {
        let view = schema.view(position)?;
        ensure!(
            !view.name().is_empty() && names.insert(view.name().to_ascii_lowercase()),
            "initial schema contains an empty or duplicate table name"
        );
    }
    Ok(names)
}

/// Validate framing without interpreting, regenerating or altering payload bytes.
pub fn validate_module_payload(blob: &[u8]) -> Result<()> {
    let container = ibcmd_restructure::configuration_service::inflate_complete_row(blob)
        .context("module is not complete raw DEFLATE")?;
    if ibcmd_module_blob::unpack_plain_text_module_body(blob).is_none() {
        ibcmd_module_blob::unpack_module_container_text(&container)
            .context("module has invalid container framing")?;
    }
    Ok(())
}

/// Resolve the master-index Languages from the active configuration descriptor.
pub fn help_search_language_codes(
    root: &ibcmd_metadata_model::metadata_model::root::export::ConfigurationServiceFacts,
    profile: BootstrapProfile,
    load: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<BTreeSet<String>> {
    let context = profile.context(root.compatibility)?;
    let identities = root
        .children
        .iter()
        .filter(|(kind, _)| kind == LANGUAGE_KIND)
        .flat_map(|(_, identities)| identities);
    Ok(declared_help_languages(identities, &context, load)?
        .into_values()
        .collect())
}

fn declared_help_languages<'a>(
    identities: impl Iterator<Item = &'a String>,
    context: &ExportContext,
    mut load: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<BTreeMap<String, String>> {
    let mut codes = BTreeSet::new();
    let mut languages = BTreeMap::new();
    for identity in identities {
        let tree = parse_row_strict(
            &ibcmd_restructure::configuration_service::inflate_complete_row(&load(identity)?)?,
        )?;
        let language = decode_object(LANGUAGE_KIND, &tree, context)?;
        let document = write_document(&language, &context.version);
        let document = MetadataXml::parse(document.as_bytes())?;
        let object = document.object()?;
        ensure!(
            object
                .attr("uuid")
                .is_some_and(|uuid| uuid.eq_ignore_ascii_case(identity)),
            "HelpSearch Language descriptor identity differs from the owner graph"
        );
        let code = object
            .child("Properties")
            .and_then(|properties| properties.child("LanguageCode"))
            .map(|code| code.text.as_str())
            .context("declared HelpSearch Language has no code")?;
        ensure!(
            protocol::valid_help_search_language(code),
            "invalid HelpSearch Language code"
        );
        ensure!(
            codes.insert(code.to_ascii_lowercase()),
            "duplicate HelpSearch Language code {code}"
        );
        languages.insert(identity.clone(), code.to_owned());
    }
    Ok(languages)
}

fn decoded_header(kind: &str, blob: &[u8], context: &ExportContext) -> Result<Header> {
    let tree =
        parse_row_strict(&ibcmd_restructure::configuration_service::inflate_complete_row(blob)?)?;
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
    Ok(Header::from_properties(
        object.attr("uuid").context("decoded object has no UUID")?,
        properties,
    ))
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
