//! Existing ordinary publication, bound to a backend-owned physical context.

use std::collections::BTreeSet;

use anyhow::{Context, Result, ensure};
use ibcmd_apply_check::apply_check::roles::{DYNAMIC_MARKER, DYNAMIC_UPDATE_INFIX};
use ibcmd_restructure::{
    configuration_service::inflate_complete_row,
    names::DbNames,
    service_cache::{DB_NAMES, DB_NAMES_EXTENSION_PREFIX, MOBILE_VERSIONS, configuration_rows},
};
use ibcmd_restructure_engine::restructure::{
    bootstrap::BootstrapProfile,
    caches::{names_tables::kind_names, root::EXCHANGE_PLAN_KIND},
};
use uuid::Uuid;

use super::{
    CONFIG_ROW_PART_BYTES, EdsPublication, PublicationPlan,
    check::{Rows, check_change, is_service},
    merge_services, same_backend,
    structural::{self, StructuralFacts},
};
use crate::restructure::plan::NameAllocation;
use crate::snapshot::{ConfigurationSnapshot, StoredRow, StoredTimestamp};

/// Exact measured builds for an existing structural transition. A
/// source dialect, compatibility mode or platform release is not a build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub enum ExistingStructuralBuild {
    Platform83_2214,
    Platform85_1529,
}

impl ExistingStructuralBuild {
    pub fn profile(self) -> BootstrapProfile {
        match self {
            Self::Platform83_2214 => BootstrapProfile::Platform83,
            Self::Platform85_1529 => BootstrapProfile::Platform85,
        }
    }

    fn name_allocation(self, profile: BootstrapProfile) -> Result<NameAllocation> {
        ensure!(
            self.profile() == profile,
            "exact structural build does not match target profile"
        );
        Ok(match self {
            Self::Platform83_2214 => NameAllocation::AppendOnly,
            Self::Platform85_1529 => NameAllocation::Platform85_1529,
        })
    }
}

/// Only a held backend reader in this crate can construct these facts.
/// The semantic source fingerprint alone does not prove that registration
/// records, service layouts or unrelated application tables were read.
#[derive(Clone, Debug)]
pub struct ChangeContext {
    source: [u8; 32],
    publication_binding: String,
    profile: BootstrapProfile,
    registration_work: bool,
    mobile_generation: Uuid,
    structural: Option<StructuralFacts>,
    structural_build: Option<ExistingStructuralBuild>,
    enum_order: EnumOrderBackend,
    flag_target: Option<FlagTarget>,
    mssql_service_refresh: bool,
    file_role_rights: Option<String>,
    eds_field: Option<EdsPublication>,
    file_report_schema: Option<super::ReportSchemaPublication>,
    retained_template_omission: Option<super::RetainedTemplateOmission>,
}

#[derive(Clone, Copy, Debug)]
enum FlagTarget {
    File,
    PostgreSql,
    SqlServer,
}

#[derive(Clone, Copy, Debug)]
enum EnumOrderBackend {
    Disabled,
    File,
    PostgreSql,
    SqlServer,
}

impl ChangeContext {
    pub(crate) fn verified(
        source: &ConfigurationSnapshot,
        publication_binding: String,
        profile: BootstrapProfile,
        registration_work: bool,
    ) -> Result<Self> {
        Ok(Self {
            source: source.fingerprint()?,
            publication_binding,
            profile,
            registration_work,
            mobile_generation: Uuid::new_v4(),
            structural: None,
            structural_build: None,
            enum_order: EnumOrderBackend::Disabled,
            flag_target: None,
            mssql_service_refresh: false,
            file_role_rights: None,
            eds_field: None,
            file_report_schema: None,
            retained_template_omission: None,
        })
    }

    pub(crate) fn with_structural_facts(mut self, facts: StructuralFacts) -> Self {
        self.structural = Some(facts);
        self
    }
    pub(crate) fn with_structural_build(mut self, build: Option<ExistingStructuralBuild>) -> Self {
        self.structural_build = build;
        self
    }

    pub(crate) fn with_file_enum_order(mut self) -> Self {
        self.enum_order = EnumOrderBackend::File;
        self
    }

    pub(crate) fn with_file_target(
        self,
        target: Option<ibcmd_platform_spec::platform::PlatformSpec>,
    ) -> Self {
        self.with_flag_target(FlagTarget::File, target)
    }

    pub(crate) fn with_postgres_target(
        self,
        target: Option<ibcmd_platform_spec::platform::PlatformSpec>,
    ) -> Self {
        self.with_flag_target(FlagTarget::PostgreSql, target)
    }

    pub(crate) fn with_mssql_module_flag(
        mut self,
        target: crate::mssql_platform_profile::MssqlNativePlatformProfile,
    ) -> Self {
        use crate::mssql_platform_profile::MssqlNativePlatformProfile as Native;
        self.flag_target = matches!(
            (self.profile, target),
            (BootstrapProfile::Platform85, Native::Platform8_5_1_1529)
        )
        .then_some(FlagTarget::SqlServer);
        self
    }

    fn with_flag_target(
        mut self,
        backend: FlagTarget,
        target: Option<ibcmd_platform_spec::platform::PlatformSpec>,
    ) -> Self {
        use crate::mssql_platform_profile::MssqlNativePlatformProfile as Native;
        // 1150 can publish measured flags without acquiring a structural
        // name-allocation policy. A release-only selector proves no build.
        self.flag_target = matches!(
            (self.profile, target.and_then(|spec| spec.native_profile())),
            (
                BootstrapProfile::Platform83,
                Some(Native::Platform8_3_27_2214)
            ) | (
                BootstrapProfile::Platform85,
                Some(Native::Platform8_5_1_1150 | Native::Platform8_5_1_1529)
            )
        )
        .then_some(backend);
        self
    }

    pub(crate) fn with_postgres_enum_order(mut self, mobile_generation: Uuid) -> Self {
        self.enum_order = EnumOrderBackend::PostgreSql;
        self.mobile_generation = mobile_generation;
        self
    }

    pub(crate) fn with_mssql_service_refresh(mut self) -> Self {
        self.mssql_service_refresh = true;
        self
    }

    pub(crate) fn with_mssql_enum_order(
        mut self,
        build: ExistingStructuralBuild,
        mobile_generation: Uuid,
    ) -> Self {
        self.enum_order = EnumOrderBackend::SqlServer;
        self.structural_build = Some(build);
        self.mobile_generation = mobile_generation;
        self
    }

    pub(crate) fn with_file_role_rights(mut self, body: String) -> Self {
        self.file_role_rights = Some(body);
        self
    }

    pub(crate) fn with_eds_field(mut self, publication: EdsPublication) -> Self {
        self.eds_field = Some(publication);
        self
    }

    pub(crate) fn has_eds_field(&self) -> bool {
        self.eds_field.is_some()
    }

    pub(crate) fn with_file_report_schema(
        mut self,
        publication: super::ReportSchemaPublication,
    ) -> Self {
        self.file_report_schema = Some(publication);
        self
    }

    pub(crate) fn with_retained_template_omission(
        mut self,
        omission: super::RetainedTemplateOmission,
    ) -> Self {
        self.retained_template_omission = Some(omission);
        self
    }
}

/// Real DBNames books are read from the held snapshot, not inferred from
/// the absence of changes in the metadata graph.
pub(crate) fn registration_work(source: &ConfigurationSnapshot) -> Result<bool> {
    let params = Rows::new(&source.params)?;
    ensure!(
        params.contains(DB_NAMES),
        "existing configuration has no main DBNames"
    );
    // The existing derived-cache schema owns the metadata-family to
    // DBNames storage-role mapping; don't introduce a second name rule.
    let registration_role = kind_names(EXCHANGE_PLAN_KIND)
        .context("missing ExchangePlan storage role")?
        .1;
    let mut work = false;
    for name in params.names().filter(|name| {
        name.eq_ignore_ascii_case(DB_NAMES)
            || name.starts_with(&DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase())
    }) {
        let packed = params.stored(name).context("context DBNames vanished")?;
        let names = DbNames::parse_strict(&inflate_complete_row(&packed)?)?;
        work |= names
            .entries
            .iter()
            .any(|entry| entry.kind.eq_ignore_ascii_case(registration_role));
    }
    Ok(work)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ServiceRegistration {
    Ordinary,
    Distributed,
}

/// A missing registration table is not evidence of an ordinary plan.
/// Cross-check the active descriptors with the allocation book before
/// choosing a physical guard, including when the book has lost all nodes.
fn verified_registration(
    active: &Rows<'_>,
    names: &DbNames,
) -> Result<Option<ServiceRegistration>> {
    use ibcmd_metadata_model::metadata_model::root::export::configuration_service_facts;
    use ibcmd_restructure::{brace::parse_row_strict, configuration_service::parse_root_plain};
    use ibcmd_restructure_engine::restructure::{
        bootstrap::DISTRIBUTED_REGISTER_KIND, caches::facts::ObjectFacts,
    };

    let node_kind = kind_names(EXCHANGE_PLAN_KIND)
        .context("missing ExchangePlan storage role")?
        .1;
    let mut nodes = BTreeSet::new();
    let mut registered = false;
    for entry in &names.entries {
        if entry.kind.eq_ignore_ascii_case(node_kind) {
            let id = Uuid::parse_str(&entry.uuid)?;
            ensure!(
                !id.is_nil() && entry.number > 0 && nodes.insert(id),
                "invalid node allocation"
            );
        } else if entry.kind.eq_ignore_ascii_case(DISTRIBUTED_REGISTER_KIND) {
            ensure!(
                !registered && entry.number > 0 && Uuid::parse_str(&entry.uuid)?.is_nil(),
                "invalid distributed register allocation"
            );
            registered = true;
        }
    }

    let bytes = |name: &str| active.plain(name)?.context("missing active metadata");
    let owner = parse_root_plain(&bytes(configuration_rows::ROOT)?)?.configuration_uuid;
    let root = configuration_service_facts(&parse_row_strict(&bytes(&owner)?)?)?;
    ensure!(root.uuid == owner, "configuration identity mismatch");
    let mut declared = false;
    let mut distributed = false;
    for (kind, ids) in root.children {
        if kind != EXCHANGE_PLAN_KIND {
            continue;
        }
        for id in ids {
            ensure!(
                nodes.remove(&Uuid::parse_str(&id)?),
                "missing or repeated node"
            );
            let object = ObjectFacts::parse(&kind, &parse_row_strict(&bytes(&id)?)?)?;
            ensure!(object.uuid == id, "exchange plan identity mismatch");
            declared = true;
            match object.number("DistributedInfoBase")? {
                0 => {}
                1 => distributed = true,
                _ => anyhow::bail!("invalid distributed flag"),
            }
        }
    }
    ensure!(
        nodes.is_empty() && registered == distributed,
        "registration inventory mismatch"
    );
    Ok(declared.then_some(if distributed {
        ServiceRegistration::Distributed
    } else {
        ServiceRegistration::Ordinary
    }))
}

/// Renewing service stamps cannot create changes for an exchange plan.
/// Only a validated service map and one unambiguous main book can select
/// the physical registration proof the SQL adapter must hold.
pub(crate) fn service_registration(
    source: &ConfigurationSnapshot,
) -> Result<Option<ServiceRegistration>> {
    let active = Rows::new(&source.active)?;
    if !super::check::exact_service_refresh(&active, &Rows::new(&source.staged)?)? {
        return Ok(None);
    }
    let params = Rows::new(&source.params)?;
    ensure!(
        !params
            .names()
            .any(|name| name.starts_with(&DB_NAMES_EXTENSION_PREFIX.to_ascii_lowercase())),
        "extension books are outside the exchange plan registration proof"
    );
    let packed = params.stored(DB_NAMES).context("main DBNames missing")?;
    let names = DbNames::parse_strict(&inflate_complete_row(&packed)?)?;
    verified_registration(&active, &names).context("cannot verify exchange plan registration")
}

/// File and PostgreSQL can restage the exact same active generation.
/// validate_for_publication proves complete row/part identity and an empty
/// deletion marker. Such a stage changes only headers, so the mere presence
/// of a Node needs no transition. The held backend must separately refuse
/// pending rows in either registration relation, even for identical input.
pub(crate) fn node_transition_required(source: &ConfigurationSnapshot) -> Result<bool> {
    if !registration_work(source)? {
        return Ok(false);
    }
    let state = source.validate_for_publication()?;
    Ok(state.active.is_none() || state.active != state.staged)
}

/// The measured ordinary module transition. Unclassified metadata, asset,
/// registration, dynamic and removal operations must take separate routes.
pub fn plan_change(
    source: &ConfigurationSnapshot,
    context: &ChangeContext,
    now: &StoredTimestamp,
) -> Result<PublicationPlan> {
    ensure!(
        source.fingerprint()? == context.source,
        "existing publication context belongs to a different snapshot"
    );
    let state = source.validate_for_publication()?;
    ensure!(
        state.active.is_some(),
        "existing publication requires an applied configuration"
    );
    let staged = state.staged.context("existing publication has no stage")?;
    ensure!(
        source.schema_storage.iter().all(|row| row.id == 0),
        "unresolved non-main schema requires an extension transition"
    );
    let params = Rows::new(&source.params)?;
    ensure!(
        !params.contains(DYNAMIC_MARKER)
            && !params
                .names()
                .any(|name| name.contains(DYNAMIC_UPDATE_INFIX)),
        "existing dynamic-generation transition requires its shared folding plan"
    );
    ensure!(
        !context.registration_work,
        "existing application nodes require a shared change-registration transition"
    );
    let identical = state.active == Some(staged);
    if identical {
        let file_or_postgres = matches!(
            now,
            StoredTimestamp::File(_) | StoredTimestamp::PostgreSql(_)
        ) && !matches!(context.enum_order, EnumOrderBackend::SqlServer);
        ensure!(
            file_or_postgres
                && context.structural.is_none()
                && context.eds_field.is_none()
                && context.file_role_rights.is_none()
                && context.file_report_schema.is_none()
                && context.retained_template_omission.is_none(),
            "identical reimport cannot carry a separate publication plan"
        );
    }
    let enum_order = match context.enum_order {
        EnumOrderBackend::File if context.structural.is_some() => {
            super::check::enum_order(source, context.profile, true, "File")?
        }
        EnumOrderBackend::PostgreSql if context.structural_build.is_some() => {
            super::check::enum_order(source, context.profile, false, "PostgreSQL")?
        }
        EnumOrderBackend::SqlServer => {
            super::check::enum_order(source, context.profile, false, "SQL Server")?
        }
        _ => None,
    };
    if enum_order.is_some() {
        context
            .structural_build
            .context("Enum order requires an exact target build (8.3.27.2214 or 8.5.1.1529)")?
            .name_allocation(context.profile)?;
    }
    let flag_owner = match (context.flag_target, now) {
        _ if identical || enum_order.is_some() || context.has_eds_field() => None,
        (Some(FlagTarget::File), StoredTimestamp::File(_)) if context.structural.is_some() => {
            super::check::file_flag(source, context.profile)?
        }
        (Some(FlagTarget::PostgreSql), StoredTimestamp::PostgreSql(_)) => {
            super::check::selected_module_flag(source, context.profile, "PostgreSQL")?
        }
        (Some(FlagTarget::SqlServer), StoredTimestamp::SqlServer(_))
            if context.structural.is_none() && context.retained_template_omission.is_none() =>
        {
            super::check::selected_module_flag(source, context.profile, "SQL Server")?
        }
        _ => None,
    };
    let mut help = Vec::new();
    let mut structural = if enum_order.is_some()
        || flag_owner.is_some()
        || context.has_eds_field()
        || context.file_report_schema.is_some()
        || context.retained_template_omission.is_some()
    {
        None
    } else if let Some(facts) = &context.structural {
        let allocation = context
            .structural_build
            .map(|build| build.name_allocation(context.profile))
            .transpose()?;
        let file_property = matches!(
            (context.flag_target, now),
            (Some(FlagTarget::File), StoredTimestamp::File(_))
        );
        ensure!(
            file_property || allocation.is_some(),
            "metadata descriptor changes require a typed service transition; existing File structural publication requires an explicit exact supported build (8.3.27.2214 or 8.5.1.1529)"
        );
        Some(structural::decide(
            source,
            &context.publication_binding,
            context.profile,
            facts,
            allocation,
            file_property,
        )?)
    } else {
        use super::check::OrdinaryStage;
        let mode = if identical {
            OrdinaryStage::IdenticalReimport
        } else if context.mssql_service_refresh && matches!(now, StoredTimestamp::SqlServer(_)) {
            OrdinaryStage::SqlModuleOrRefresh
        } else {
            OrdinaryStage::Change
        };
        help = check_change(
            source,
            context.profile,
            matches!(now, StoredTimestamp::File(_)) && context.file_role_rights.is_none(),
            context.file_role_rights.as_deref(),
            mode,
        )?;
        None
    };
    for row in source
        .active
        .iter()
        .chain(&source.staged)
        .chain(&source.params)
        .chain(&source.files)
    {
        ensure!(
            same_backend(&row.creation, now) && same_backend(&row.modified, now),
            "publication clock belongs to a different storage backend"
        );
    }
    let mut output = source.clone();
    let property_owner = match &structural {
        Some(structural::Transition::Property { owner, .. }) => Some(owner),
        _ => flag_owner.as_ref(),
    };
    if let Some(owner) = property_owner
        && !matches!(now, StoredTimestamp::SqlServer(_))
    {
        // File and PostgreSQL preserve unchanged parts and their clocks.
        // The SQL Server transaction copies all four rows with both staged clocks.
        output.staged.retain(|row| {
            row.name.eq_ignore_ascii_case(owner)
                || row.name.eq_ignore_ascii_case(configuration_rows::VERSIONS)
        });
    }
    if let Some(schema) = &context.file_report_schema {
        schema.retain_stage(&mut output);
    }
    if let Some(body) = context.file_role_rights.as_deref() {
        // Keep unrelated preimages. The ordinary generation's checked
        // service rows travel with the new Rights body and versions map.
        output
            .staged
            .retain(|row| row.name.eq_ignore_ascii_case(body) || is_service(&row.name));
    }
    let mut replaced = output
        .staged
        .iter()
        .map(|row| row.name.to_lowercase())
        .collect::<BTreeSet<_>>();
    // A proved Role body omission also removes its old physical parts.
    replaced.extend(context.file_role_rights.iter().cloned());
    output
        .active
        .retain(|row| !replaced.contains(&row.name.to_lowercase()));
    output.active.append(&mut output.staged);
    output
        .active
        .retain(|row| !row.name.eq_ignore_ascii_case(configuration_rows::DELETED));
    if let Some(omission) = &context.retained_template_omission {
        let StoredTimestamp::SqlServer(_) = now else {
            anyhow::bail!("retained Template omission uses the SQL Server executor");
        };
        omission.require_source(source)?;
        output
            .active
            .retain(|row| !row.name.eq_ignore_ascii_case(omission.body()));
    }
    let mut warnings = Vec::new();
    if let Some(plan) = &mut structural {
        structural::publish(source, &mut output, plan, now)?;
    }
    if let Some(order) = &enum_order {
        for row in &order.params {
            structural::replace(&mut output.params, &row.name, &row.bytes, true, now)?;
        }
    }
    if let Some(eds) = &context.eds_field {
        eds.publish(&mut output, now)?;
    }
    if let Some(schema) = &context.file_report_schema {
        schema.publish(&mut output, now)?;
    }
    if let Some(mobile) = Rows::new(&source.files)?.stored(MOBILE_VERSIONS) {
        let next = crate::mssql_config_apply::versions::mobile_versions_prepend(
            &mobile,
            context.mobile_generation,
        )?;
        replace_mobile(&mut output.files, &next, now)?;
    } else {
        warnings
            .push("Files.MobileVersions.dat is absent; mobile clients get no new version".into());
    }
    merge_services(&mut output.files, &help, now)?;
    output.validate_for_portable_apply()?;
    output.fingerprint()?;
    Ok(PublicationPlan {
        source: context.source,
        output,
        created_tables: Vec::new(),
        initial_rows: Vec::new(),
        existing_initial_rows: Vec::new(),
        structural,
        enum_order: enum_order.map(|order| order.transition),
        preserved_platform_state: if matches!(context.enum_order, EnumOrderBackend::SqlServer) {
            vec!["other application records", "extension records"]
        } else {
            vec!["application and extension records"]
        },
        generation: staged,
        context: Some(context.publication_binding.clone()),
        warnings,
    })
}

fn replace_mobile(rows: &mut Vec<StoredRow>, bytes: &[u8], now: &StoredTimestamp) -> Result<()> {
    let original = rows
        .iter()
        .filter(|row| row.name.eq_ignore_ascii_case(MOBILE_VERSIONS))
        .cloned()
        .collect::<Vec<_>>();
    let first = original
        .iter()
        .find(|row| row.part == 0)
        .context("MobileVersions.dat has no first part")?;
    rows.retain(|row| !row.name.eq_ignore_ascii_case(MOBILE_VERSIONS));
    for (part, chunk) in bytes.chunks(CONFIG_ROW_PART_BYTES).enumerate() {
        let part = u32::try_from(part)?;
        let header = original
            .iter()
            .find(|row| row.part == part)
            .unwrap_or(first);
        rows.push(StoredRow {
            name: first.name.clone(),
            part,
            creation: now.clone(),
            modified: now.clone(),
            attributes: header.attributes,
            data_size: u64::try_from(bytes.len())?,
            bytes: chunk.to_vec(),
        });
    }
    Ok(())
}
