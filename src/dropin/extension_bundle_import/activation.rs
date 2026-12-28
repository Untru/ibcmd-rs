//! Ordinary, already registered local extension content activation.
//! Shared graph proof is separate from each backend's held physical writer.
use super::*;

#[derive(Serialize)]
pub(crate) struct Report {
    extension: String,
    pub no_op: bool,
    applied: bool,
    consumed_staged_rows: usize,
    new_cas_rows: usize,
    backup: Option<PathBuf>,
}

impl Report {
    pub(super) fn no_op(name: &str) -> Self {
        Self::published(name, false, 0, 0, None)
    }
    pub(super) fn published(
        name: &str,
        changed: bool,
        consumed: usize,
        new_cas: usize,
        backup: Option<PathBuf>,
    ) -> Self {
        Self {
            extension: name.to_owned(),
            no_op: !changed && consumed == 0,
            applied: changed,
            consumed_staged_rows: consumed,
            new_cas_rows: new_cas,
            backup,
        }
    }
}

pub(in crate::dropin) fn require_direct_postgres(common: &Common) -> Result<()> {
    ensure!(
        common.db_path.is_none()
            && common.user.is_none()
            && common.password.is_none()
            && common.rac.is_none()
            && common.ras_endpoint.is_none()
            && common.cluster_id.is_none()
            && common.infobase_id.is_none()
            && common.sqlcmd.is_none(),
        "PostgreSQL apply расширения поддерживает только прямое разрешённое подключение к СУБД для проверки состояния расширения"
    );
    Ok(())
}

pub(in crate::dropin) fn run_cli(
    request: &super::super::parse::ApplyRequest,
    postgres_only: bool,
) -> i32 {
    use super::super::{APPLY, OutputReport};
    let config = match resolve(&request.common) {
        Ok(config) => config,
        Err(error) => return APPLY.fail_with(&format!("{error:#}"), None),
    };
    if postgres_only
        && (config.file_infobase.is_some() || !crate::infobase::is_postgres(&config.dbms))
    {
        return APPLY.fail_with(
            "PostgreSQL extension apply resolved another storage backend",
            request.common.report.as_deref(),
        );
    }
    let report = if let Some(path) = &config.file_infobase {
        let data = ibcmd_filedb::data_file(path);
        OutputReport::prepare(
            data.parent().unwrap_or(path),
            request.common.report.as_deref(),
            true,
        )
    } else {
        OutputReport::prepare(Path::new("."), request.common.report.as_deref(), false)
    };
    let report = match report {
        Ok(report) => report,
        Err(error) => return APPLY.fail_with(&format!("{error:#}"), None),
    };
    match run(request, &config) {
        Ok(value) => {
            if value.no_op {
                println!("[INFO] Обновление конфигурации базы данных не требуется");
            }
            report.succeed(APPLY, &value)
        }
        Err(error) => report.fail(APPLY, &format!("{error:#}")),
    }
}

pub(crate) fn apply_direct(common: &Common) -> Result<Report> {
    use super::super::parse::{ApplyRequest, DynamicMode, ExclusivityMode, SessionTerminate};
    let request = ApplyRequest {
        common: common.clone(),
        force: false,
        dynamic: DynamicMode::Disable,
        session_terminate: SessionTerminate::Disable,
        session_terminate_message: None,
        exclusivity: ExclusivityMode::Sql,
        backup: crate::mssql_config_apply::BackupPolicy::None,
        expected_stage: None,
    };
    let config = resolve(common)?;
    run(&request, &config)
}

fn run(request: &super::super::parse::ApplyRequest, config: &ConnectionConfig) -> Result<Report> {
    use super::super::parse::{DynamicMode, ExclusivityMode, SessionTerminate};
    let _engine = ibcmd_cancel::engine();
    ensure!(
        request.dynamic != DynamicMode::Force
            && request.session_terminate == SessionTerminate::Disable
            && request.exclusivity == ExclusivityMode::Sql,
        "ordinary extension apply requires exclusive publication without session termination"
    );
    let common = &request.common;
    ensure!(
        common.cluster_id.is_none() && common.infobase_id.is_none(),
        "ordinary extension apply accepts only direct database targets"
    );
    ensure!(
        std::env::var_os("IBCMD_RS_ROW_OVERRIDE_DIR").is_none(),
        "extension apply cannot use research row overrides"
    );
    let name = common
        .extension
        .as_deref()
        .context("extension name missing")?;
    validate_name(name)?;
    let platform = super::super::first_profile::existing_platform(common, config)?
        .context("ordinary extension apply requires the exact measured platform build")?;
    let version = match platform.display() {
        "8.3.27.2214" => Version::V2_20,
        "8.5.1.1529" => Version::V2_21,
        _ => anyhow::bail!("unmeasured ordinary extension apply build {platform}"),
    };
    ensure!(
        !config.xml_version_given || config.legacy_source_version()? == version,
        "requested extension apply source/profile differs"
    );
    if let Some(path) = &config.file_infobase {
        super::super::file_apply::require_options(request)?;
        ensure!(
            request.expected_stage.is_none(),
            "File extension apply does not accept an expected main-configuration stage"
        );
        return super::file::apply_existing(path, name, version, common.temp.as_deref());
    }
    if let Some(target) = config.postgres()? {
        require_direct_postgres(common)?;
        super::super::postgres_apply::require_supported_options(request)?;
        return super::postgres::apply_existing(&target, name, version, common.temp.as_deref());
    }
    crate::infobase::ensure_mssql(&config.dbms)?;
    super::mssql::apply_existing(common, config, name, version, common.temp.as_deref())
}

pub(super) struct Selected {
    pub register: Option<Box<file_register::Update>>,
    pub id: [u8; 16],
    pub old_digest: [u8; 20],
    pub new_digest: [u8; 20],
    pub old_version: String,
    pub new_version: String,
    pub physical_names: BTreeSet<String>,
    pub cas: BTreeMap<String, Vec<u8>>,
}

impl Selected {
    pub fn changed(&self) -> bool {
        self.old_digest != self.new_digest
    }
}

/// The separately witnessed MSSQL 27 lifecycle row; File has no such
/// admitted row and this does not establish any PostgreSQL marker format.
pub(super) fn mssql_final_marker(id: [u8; 16]) -> String {
    format!("dbStruFinal{}", extension_namespace_prefix(id))
}

/// The current stage writer uses one complete part per logical body. A
/// prepared peer cannot be misattributed by a prefix or case alias.
pub(super) struct PreparedRow<'a> {
    pub name: &'a str,
    pub part: u32,
    pub attributes: u32,
    pub total: u64,
    pub bytes: &'a [u8],
}

pub(super) fn identity_version(archive: &Archive) -> Result<String> {
    let key = archive.manifest.identity().configuration_id.to_string();
    crate::mssql_extension_tree_load::stored_root_version(
        archive
            .rows
            .get(&key)
            .context("missing selected extension descriptor")?,
        &key,
    )
}

/// Reconstruct the exact allowed overlay from decoded active and staged
/// trees; compare every packed logical body independently (raw deflate
/// representations need not be identical). The input manifest already
/// establishes the complete logical census and content hashes.
fn verify_overlay(
    active: &Archive,
    staged: &Archive,
    base: BaseIndexProvider,
    backend: &'static str,
    temporary: Option<&Path>,
) -> Result<(bool, Option<Box<file_register::Update>>)> {
    with_private_payload(temporary, |scratch| {
        let old = scratch.join("active");
        let edited = scratch.join("edited");
        let report = active.render(&old, base.clone(), backend)?;
        staged.render(&edited, base, backend)?;
        let expected = overlay(
            active,
            &old,
            &edited,
            &report,
            backend == "storage:file-configcas" && active.version == Version::V2_20,
        )?;
        let reference = expected.as_ref().unwrap_or(active);
        let mut decoder =
            PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source);
        for (name, packed) in &staged.rows {
            crate::cancel::check()?;
            if name == "configinfo" {
                continue;
            }
            let expected = &reference.rows[name];
            if packed != expected {
                let plain = decoder
                    .decode_with_check(PayloadEncoding::RawDeflate, expected, &mut check)?
                    .into_bytes();
                decoder
                    .verify_exact_with_check(
                        PayloadEncoding::RawDeflate,
                        packed,
                        &plain,
                        &mut check,
                    )
                    .with_context(|| {
                        format!("prepared extension changed unmeasured stored state in {name}")
                    })?;
            }
        }
        Ok((
            expected.is_some(),
            expected.and_then(|archive| archive.register),
        ))
    })
}

pub(super) fn prepare<'a>(
    name: &str,
    version: Version,
    members: Vec<Member>,
    prepared: impl IntoIterator<Item = PreparedRow<'a>>,
    base: BaseIndexProvider,
    backend: &'static str,
    temporary: Option<&Path>,
) -> Result<Option<Selected>> {
    let mut prefixes = BTreeMap::new();
    let mut names = BTreeSet::new();
    for member in members {
        ensure!(
            member.active.version == version,
            "active extension differs from requested storage profile"
        );
        validate_name(&member.name)?;
        ensure!(
            names.insert(member.name.clone()),
            "ambiguous extension name"
        );
        let prefix = extension_namespace_prefix(member.physical_id);
        ensure!(
            prefixes.insert(prefix, member).is_none(),
            "ambiguous extension stage namespace"
        );
    }
    ensure!(
        names.contains(name),
        "named existing extension missing from held registry"
    );
    let mut groups = BTreeMap::<String, BTreeMap<String, Vec<u8>>>::new();
    for row in prepared {
        crate::cancel::check()?;
        let (prefix, logical) = row
            .name
            .split_once("__")
            .context("unknown extension stage filename")?;
        ensure!(
            prefixes.contains_key(prefix)
                && !logical.is_empty()
                && row.part == 0
                && row.attributes == 0
                && row.total == u64::try_from(row.bytes.len())?,
            "unclassified existing extension stage row"
        );
        ensure!(
            groups
                .entry(prefix.to_owned())
                .or_default()
                .insert(logical.to_owned(), copy(row.bytes)?)
                .is_none(),
            "ambiguous prepared logical row"
        );
    }
    let mut selected = None;
    for (prefix, rows) in groups {
        let member = &prefixes[&prefix];
        if let Some(candidate) = prepare_member(
            name,
            version,
            member,
            rows,
            base.clone(),
            backend,
            temporary,
        )? {
            selected = Some(candidate);
        }
    }
    Ok(selected)
}

/// Check the complete staged graph for one held member. Peer archives can be
/// dropped immediately after their staged identity and census are checked.
pub(super) fn prepare_member(
    name: &str,
    version: Version,
    member: &Member,
    rows: BTreeMap<String, Vec<u8>>,
    base: BaseIndexProvider,
    backend: &'static str,
    temporary: Option<&Path>,
) -> Result<Option<Selected>> {
    let prefix = extension_namespace_prefix(member.physical_id);
    let staged = Archive::admit(rows)?;
    ensure!(
        staged.version == version
            && staged.manifest.identity() == member.active.manifest.identity()
            && staged.rows.keys().eq(member.active.rows.keys()),
        "prepared extension identity or complete logical census changed"
    );
    if member.name != name {
        return Ok(None);
    }
    let old_digest: [u8; 20] = sha1::Sha1::digest(&member.active.rows["configinfo"]).into();
    let new_digest: [u8; 20] = sha1::Sha1::digest(&staged.rows["configinfo"]).into();
    let (changed, register) = verify_overlay(&member.active, &staged, base, backend, temporary)?;
    ensure!(
        changed == (old_digest != new_digest),
        "prepared manifest digest differs from independently allowed edit"
    );
    let old_version = identity_version(&member.active)?;
    let new_version = identity_version(&staged)?;
    let mut cas = BTreeMap::new();
    let mut physical_names = BTreeSet::new();
    for (logical, bytes) in staged.rows {
        crate::cancel::check()?;
        ensure!(
            physical_names.insert(format!("{prefix}__{logical}")),
            "duplicate selected prepared filename"
        );
        let hash = format!("{:x}", sha1::Sha1::digest(&bytes));
        if let Some(existing) = cas.insert(hash, bytes.clone()) {
            ensure!(existing == bytes, "prepared content digest collision");
        }
    }
    Ok(Some(Selected {
        register,
        id: member.physical_id,
        old_digest,
        new_digest,
        old_version,
        new_version,
        physical_names,
        cas,
    }))
}

/// Bind immutable existing physical content to the selected prospective
/// CAS rows, with no rewriting of retained content.
pub(super) fn missing_cas<'a>(
    selected: &Selected,
    existing: impl IntoIterator<Item = PreparedRow<'a>>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut census = super::physical_census::Census::default();
    let mut content = BTreeMap::<String, BTreeMap<u32, Vec<u8>>>::new();
    for row in existing {
        census.add(
            true,
            row.name,
            row.part,
            row.total,
            row.attributes,
            Some(row.bytes.len() as u64),
        )?;
        if selected.cas.contains_key(row.name) {
            ensure!(
                content
                    .entry(row.name.to_owned())
                    .or_default()
                    .insert(row.part, copy(row.bytes)?)
                    .is_none(),
                "duplicate retained CAS part"
            );
        }
    }
    census.finish()?;
    let mut missing = BTreeMap::new();
    for (name, bytes) in &selected.cas {
        if let Some(parts) = content.remove(name) {
            let mut offset = 0usize;
            for part in parts.values() {
                let end = offset
                    .checked_add(part.len())
                    .context("CAS comparison overflow")?;
                ensure!(
                    bytes.get(offset..end) == Some(part.as_slice()),
                    "immutable retained CAS content collision"
                );
                offset = end;
            }
            ensure!(offset == bytes.len(), "immutable retained CAS size differs");
        } else {
            missing.insert(name.clone(), copy(bytes)?);
        }
    }
    Ok(missing)
}
