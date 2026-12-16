//! Directory conversion keeps physical payloads in owned stages; the public model stays authoritative.
use crate::{
    ConversionOptions, Disposition, EdtError,
    borrowed_common_modules::BorrowedCommonModules,
    borrowed_descriptors::BorrowedDescriptors,
    borrowed_languages::{self, BorrowedLanguages},
    codec,
    disk::{self, Inventory},
    interfaces, provenance,
};
use ibcmd_core::{identity::ObjectUuid, model::CanonicalConfiguration};
use morph1c_core::{ir::Configuration, version::FormatVersion};
use morph1c_pipeline::Format;
use rayon::prelude::*;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub struct DirectoryFileAccounting {
    pub path: String,
    pub disposition: Disposition,
}
#[derive(Debug)]
pub struct DirectorySource {
    _owner: tempfile::TempDir,
    inventory: Inventory,
}
#[derive(Debug)]
pub struct DirectoryConversion {
    _owner: tempfile::TempDir,
    output: Inventory,
    pub canonical: CanonicalConfiguration,
    pub accounting: Vec<DirectoryFileAccounting>,
    pub extensions: Vec<crate::SourceExtensionUse>,
    empty_subsystem_command_interfaces: BTreeMap<String, ObjectUuid>,
}
#[derive(Debug)]
pub struct BaseReferenceXml {
    _owner: tempfile::TempDir,
    root: PathBuf,
}
impl BaseReferenceXml {
    /// Private owned stage root holding the converted base XML descriptors and
    /// adopted form layouts until dropped.
    pub fn stage_root(&self) -> &Path {
        &self.root
    }
}
/// Convert a pruned read-only EDT main configuration staging directory directly
/// to Designer XML for extension compilation lookup without full-project disk
/// round-trip accounting.
pub fn convert_base_reference_edt_to_xml(
    pruned_project_dir: &Path,
    options: &ConversionOptions,
) -> Result<BaseReferenceXml, EdtError> {
    let version = codec::options(options)?;
    let manifest_path = pruned_project_dir.join("DT-INF/PROJECT.PMF");
    disk::ordinary(&manifest_path, false)?;
    let manifest_bytes = fs::read(&manifest_path).map_err(EdtError::source)?;
    let base = codec::project_version_bytes(&manifest_bytes, options, version)?;
    if base.is_some() {
        return Err(EdtError::new(
            "base reference must be a main EDT configuration, not an extension",
        ));
    }
    let src_dir = pruned_project_dir.join("src");
    disk::ordinary(&src_dir.join("Configuration/Configuration.mdo"), false)?;
    let mut config = codec::read_codec(Format::Edt, &src_dir, version)?;
    codec::project_designer_defaults(&mut config, version, &src_dir)?;
    let owner = stage()?;
    let rendered = owner.path().join("rendered");
    morph1c_core::version::with_roundtrip_target(version, || {
        morph1c_pipeline::write_config(Format::Designer, &config, &rendered)
    })
    .map_err(EdtError::source)?;
    Ok(BaseReferenceXml {
        _owner: owner,
        root: rendered,
    })
}
/// Copies a complete input to a private owned snapshot; no payload-size/file-count validity ceiling.
pub fn read_directory_source(path: impl AsRef<Path>) -> Result<DirectorySource, EdtError> {
    let owner = stage()?;
    let inventory = Inventory::snapshot(path.as_ref(), &owner.path().join("input"))?;
    Ok(DirectorySource {
        _owner: owner,
        inventory,
    })
}
/// Copies and validates the required EDT project envelope before conversion.
pub fn read_directory_project(path: impl AsRef<Path>) -> Result<DirectorySource, EdtError> {
    let source = read_directory_source(path)?;
    source.require_project()?;
    Ok(source)
}
impl DirectorySource {
    fn require_project(&self) -> Result<(), EdtError> {
        if self.inventory.entry("DT-INF/PROJECT.PMF").is_none() {
            return Err(EdtError::new("missing DT-INF/PROJECT.PMF"));
        }
        if self
            .inventory
            .entry("src/Configuration/Configuration.mdo")
            .is_none()
        {
            return Err(EdtError::new("missing src/Configuration/Configuration.mdo"));
        }
        Ok(())
    }
    pub fn file_count(&self) -> usize {
        self.inventory.entries.len()
    }
    /// Visits complete metadata envelopes one at a time for the CLI's explicit profile check.
    pub fn visit_xml_descriptors<E: std::fmt::Display>(
        &self,
        mut visitor: impl FnMut(&str, &[u8]) -> Result<(), E>,
    ) -> Result<(), EdtError> {
        for index in 0..self.inventory.entries.len() {
            if self.inventory.entries[index].metadata {
                let bytes = self.inventory.read_entry(index)?;
                visitor(&self.inventory.entries[index].path, &bytes).map_err(EdtError::source)?;
            }
        }
        Ok(())
    }
    pub fn xml_to_edt(&self, options: &ConversionOptions) -> Result<DirectoryConversion, EdtError> {
        xml_to_edt(self, options)
    }
    pub fn edt_to_xml(&self, options: &ConversionOptions) -> Result<DirectoryConversion, EdtError> {
        edt_to_xml(self, options, None, None)
    }
    /// Convert an extension using the verified base metadata for inherited fields.
    pub fn edt_to_xml_with_base(
        &self,
        options: &ConversionOptions,
        base_source: &Path,
    ) -> Result<DirectoryConversion, EdtError> {
        edt_to_xml(self, options, Some(base_source), None)
    }

    /// Use the pretranslation EDT proof for detached inherited form layouts.
    pub fn edt_to_xml_with_translated_forms(
        &self,
        options: &ConversionOptions,
        base_source: &Path,
        proof: &crate::DetachedFormTranslationProof,
    ) -> Result<DirectoryConversion, EdtError> {
        edt_to_xml(self, options, Some(base_source), Some(proof))
    }
}
impl DirectoryConversion {
    pub fn file_count(&self) -> usize {
        self.output.entries.len()
    }
    pub fn byte_len(&self) -> u64 {
        self.output.bytes
    }
    pub fn verify(&self) -> Result<(), EdtError> {
        self.output.verify()
    }
    /// Private owned stage root holding the verified converted tree until dropped.
    pub fn stage_root(&self) -> &Path {
        &self.output.root
    }
    /// Explicit empty adopted subsystem bodies omitted from Designer XML.
    pub fn empty_subsystem_command_interfaces(&self) -> &BTreeMap<String, ObjectUuid> {
        &self.empty_subsystem_command_interfaces
    }
    /// Stream-copy into a sibling, verify all bytes and exclusively publish a new directory.
    pub fn publish_new(&self, destination: impl AsRef<Path>) -> Result<(), EdtError> {
        let destination = destination.as_ref();
        absent(destination)?;
        let parent = destination
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let temporary = tempfile::Builder::new()
            .prefix(".ibcmd-new-")
            .disable_cleanup(keep_fixtures())
            .tempdir_in(parent)
            .map_err(EdtError::source)?;
        let staging = temporary.path().join("tree");
        let copied = self.output.copy_to(&staging)?;
        copied.verify()?;
        absent(destination)?;
        ibcmd_xml::source_tree::rename_directory_new(&staging, destination)
            .map_err(EdtError::source)
    }
}
fn absent(path: &Path) -> Result<(), EdtError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(EdtError::new("destination already exists")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(EdtError::source(error)),
    }
}
fn keep_fixtures() -> bool {
    std::env::var_os("IBCMD_TEST_KEEP_FIXTURES").is_some_and(|value| value == "1")
}
fn cleanup_stage(path: &Path) -> Result<(), EdtError> {
    if !keep_fixtures() {
        fs::remove_dir_all(path).map_err(EdtError::source)?;
    }
    Ok(())
}
fn stage() -> Result<tempfile::TempDir, EdtError> {
    tempfile::Builder::new()
        .prefix("ibcmd-edt-disk-")
        .disable_cleanup(keep_fixtures())
        .tempdir()
        .map_err(EdtError::source)
}
fn write_with_interfaces(
    format: Format,
    config: &Configuration,
    dest: &Path,
    version: FormatVersion,
    iface_files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), EdtError> {
    morph1c_core::version::with_roundtrip_target(version, || {
        morph1c_pipeline::write_config(format, config, dest)
    })
    .map_err(EdtError::source)?;
    if format == Format::Designer {
        interfaces::write_to_dir(dest, interfaces::DESIGNER_PREFIX, iface_files)?;
    }
    Ok(())
}
fn render_with_interfaces(
    format: Format,
    config: &Configuration,
    dest: &Path,
    version: FormatVersion,
    iface_files: &BTreeMap<String, Vec<u8>>,
) -> Result<Inventory, EdtError> {
    write_with_interfaces(format, config, dest, version, iface_files)?;
    Inventory::scan(dest)
}
fn read_config(
    format: Format,
    inventory: &Inventory,
    version: FormatVersion,
) -> Result<Configuration, EdtError> {
    let config = codec::read_codec(format, &inventory.root, version)?;
    inventory.verify()?;
    Ok(config)
}

fn native_body_closure(
    config: &Configuration,
    rebuilt: &Inventory,
    profile: FormatVersion,
) -> Result<std::collections::BTreeSet<String>, EdtError> {
    let Some(index) = rebuilt.entry("ConfigDumpInfo.xml") else {
        return Ok(std::collections::BTreeSet::new());
    };
    let manifest = rebuilt.read_entry(index)?;
    if formats_xml::form::read_native_data_path_annotation(&manifest, profile)
        .map_err(EdtError::source)?
        .is_none()
    {
        return Ok(std::collections::BTreeSet::new());
    }
    let restored = read_config(Format::Designer, rebuilt, profile)?;
    codec::data_path_body_closure(config, &restored, &manifest, profile)
}

fn accounting(
    source: &Inventory,
    rebuilt: &Inventory,
    format: Format,
    profile: FormatVersion,
    restored_forms: &std::collections::BTreeSet<String>,
) -> Result<Vec<DirectoryFileAccounting>, EdtError> {
    enum EntryOutcome {
        Accounted(DirectoryFileAccounting),
        Fatal(EdtError),
        Failed(Option<(String, String)>),
    }
    const ACCOUNTING_CHUNK_SIZE: usize = 256;
    // A regenerated tree carries the writer's composed (NFC) name spelling, while the
    // source tree may carry the decomposed (NFD) spelling the filesystem stored. Match
    // the two as the same file; the emitted accounting path stays the source spelling.
    let rebuilt_index = normalized_body_index(rebuilt)?;
    let restored_normalized = restored_forms
        .iter()
        .map(|path| disk::normalized_path(path).into_owned())
        .collect::<std::collections::BTreeSet<_>>();
    let mut accounting = Vec::with_capacity(source.entries.len());
    let mut failures = Vec::new();
    let mut count = 0usize;
    for (chunk_idx, chunk) in source.entries.chunks(ACCOUNTING_CHUNK_SIZE).enumerate() {
        let base_index = chunk_idx * ACCOUNTING_CHUNK_SIZE;
        let capture_details = failures.len() < 128;
        let outcomes: Vec<EntryOutcome> = chunk
            .par_iter()
            .enumerate()
            .map(|(offset, entry)| {
                let index = base_index + offset;
                if format == Format::Designer && entry.path == "ConfigDumpInfo.xml" {
                    let original = match source.read_entry(index) {
                        Ok(bytes) => bytes,
                        Err(error) => return EntryOutcome::Fatal(error),
                    };
                    let generated = match rebuilt_index
                        .get(disk::normalized_path(&entry.path).as_ref())
                        .map(|other| rebuilt.read_entry(*other))
                        .transpose()
                    {
                        Ok(bytes) => bytes,
                        Err(error) => return EntryOutcome::Fatal(error),
                    };
                    let typed = match formats_xml::form::compare_native_data_path_annotations(
                        &original,
                        generated.as_deref(),
                        profile,
                    )
                    .map_err(EdtError::source)
                    {
                        Ok(value) => value,
                        Err(error) => return EntryOutcome::Fatal(error),
                    };
                    return match typed {
                        Some(true) => EntryOutcome::Accounted(DirectoryFileAccounting {
                            path: entry.path.clone(),
                            disposition: Disposition::Converted,
                        }),
                        Some(false) => EntryOutcome::Fatal(EdtError::new(
                            "CURRENT annotated ConfigDumpInfo did not regenerate its typed control",
                        )),
                        None => EntryOutcome::Accounted(DirectoryFileAccounting {
                            path: entry.path.clone(),
                            disposition: Disposition::Retained,
                        }),
                    };
                }
                let rebuilt_entry = rebuilt_index
                    .get(disk::normalized_path(&entry.path).as_ref())
                    .copied();
                let result = match rebuilt_entry {
                    Some(_) if entry.path.ends_with(".mdo") || entry.metadata => {
                        Ok(Some(Disposition::Converted))
                    }
                    Some(other) => {
                        disk::compare_bodies(source, rebuilt, index, other).map(|same| {
                            (same
                                || restored_normalized
                                    .contains(disk::normalized_path(&entry.path).as_ref()))
                            .then_some(Disposition::Converted)
                        })
                    }
                    None if format == Format::Designer && entry.path == "ConfigDumpInfo.xml" => {
                        Ok(Some(Disposition::Retained))
                    }
                    None if format == Format::Edt
                        && orphan_common_module_source(source, &entry.path) =>
                    {
                        Ok(Some(Disposition::Retained))
                    }
                    None => Ok(None),
                };
                match result {
                    Ok(Some(disposition)) => EntryOutcome::Accounted(DirectoryFileAccounting {
                        path: entry.path.clone(),
                        disposition,
                    }),
                    outcome if capture_details => {
                        let reason = match outcome {
                            Err(error) => error.to_string(),
                            _ if rebuilt_entry.is_none() => {
                                "source file has no regenerated body/descriptor entry".to_owned()
                            }
                            _ => "body codec did not regenerate all source bytes/semantics"
                                .to_owned(),
                        };
                        EntryOutcome::Failed(Some((
                            entry.path.clone(),
                            reason.chars().take(1024).collect::<String>(),
                        )))
                    }
                    _ => EntryOutcome::Failed(None),
                }
            })
            .collect();
        for outcome in outcomes {
            match outcome {
                EntryOutcome::Accounted(item) => accounting.push(item),
                EntryOutcome::Fatal(error) => return Err(error),
                EntryOutcome::Failed(detail) => {
                    count = count
                        .checked_add(1)
                        .ok_or_else(|| EdtError::new("file failure count overflow"))?;
                    if failures.len() < 4096
                        && let Some((path, reason)) = detail
                    {
                        failures.push(format!("{path}: {reason}"));
                    }
                }
            }
        }
    }
    if count != 0 {
        return Err(EdtError::new(format!(
            "{count} source files failed complete body accounting (showing {}):\n{}",
            failures.len(),
            failures.join("\n")
        )));
    }
    Ok(accounting)
}
/// Index a regenerated tree by the NFC form of its paths (see [`disk::normalized_path`]).
/// Two entries folding to the same file is an ambiguity, not a match: fail closed.
fn normalized_body_index(rebuilt: &Inventory) -> Result<BTreeMap<String, usize>, EdtError> {
    let mut index = BTreeMap::new();
    for (position, entry) in rebuilt.entries.iter().enumerate() {
        let key = disk::normalized_path(&entry.path).into_owned();
        if index.insert(key, position).is_some() {
            return Err(EdtError::new(format!(
                "{}: regenerated tree has two paths that normalize to the same file",
                entry.path
            )));
        }
    }
    Ok(index)
}
/// A `CommonModules/<name>/Module.bsl` whose directory carries no `<name>.mdo`: the EDT
/// project holds it as a stray workspace artifact that the roster-driven metadata reader
/// cannot see (it is absent from `Configuration.mdo`). Both dialects ignore it, so the
/// conversion accounts it as source-only instead of failing the whole project. A module
/// belonging to a declared object is still a hard failure when its body cannot regenerate.
fn orphan_common_module_source(source: &Inventory, path: &str) -> bool {
    let parts = path.split('/').collect::<Vec<_>>();
    if parts.len() != 3 || parts[0] != "CommonModules" || parts[2] != "Module.bsl" {
        return false;
    }
    let descriptor = format!("CommonModules/{}/{}.mdo", parts[1], parts[1]);
    source.entry(&descriptor).is_none()
}
fn xml_to_edt(
    source: &DirectorySource,
    options: &ConversionOptions,
) -> Result<DirectoryConversion, EdtError> {
    let version = codec::options(options)?;
    let runtime = options.runtime_version.as_deref().ok_or_else(|| {
        EdtError::new("XML to EDT requires an explicit runtime_version for PROJECT.PMF")
    })?;
    if codec::runtime_format(runtime)? != version {
        return Err(EdtError::new("runtime version disagrees with XML dialect"));
    }
    if source
        .inventory
        .entries
        .iter()
        .any(|entry| entry.path.starts_with(provenance::PREFIX))
    {
        return Err(EdtError::new(
            "XML input occupies reserved provenance namespace",
        ));
    }
    if let Some(root) = source.inventory.entry("Configuration.xml") {
        codec::validate_xml_to_edt_root(&source.inventory.read_entry(root)?)?;
    }
    let owner = stage()?;
    let config = read_config(Format::Designer, &source.inventory, version)?;
    let iface_files =
        interfaces::collect_from_inventory(&source.inventory, interfaces::DESIGNER_PREFIX)?;
    let rebuilt = render_with_interfaces(
        Format::Designer,
        &config,
        &owner.path().join("rebuilt"),
        version,
        &iface_files,
    )?;
    let forms = native_body_closure(&config, &rebuilt, version)?;
    let files = accounting(
        &source.inventory,
        &rebuilt,
        Format::Designer,
        version,
        &forms,
    )?;
    cleanup_stage(&rebuilt.root)?;
    let project = owner.path().join("project");
    fs::create_dir(&project).map_err(EdtError::source)?;
    codec::write_edt_project(&config, &project.join("src"), version)?;
    interfaces::write_to_dir(&project, interfaces::EDT_PREFIX, &iface_files)?;
    // Identical profile/control serialization to the existing public memory lane.
    codec::write_project_controls(&config, &project, runtime)?;
    let generated = Inventory::scan(&project)?;
    retain(&source.inventory, &generated, options, &config)?;
    let output = Inventory::scan_with_hint(&project, &generated)?;
    let returned_source = output.sub_inventory("src/")?;
    let returned = read_config(Format::Edt, &returned_source, version)?;
    if provenance::semantic_digest(&returned)? != provenance::semantic_digest(&config)? {
        return Err(EdtError::new(
            "generated EDT differs from source typed semantics",
        ));
    }
    let canonical = codec::canonical_inventory_with_policy(
        &source.inventory,
        options,
        ibcmd_core::source_policy::SourceOperationPolicy::source_operation(),
    )?;
    source.inventory.verify()?;
    output.verify()?;
    Ok(DirectoryConversion {
        _owner: owner,
        output,
        canonical,
        accounting: files,
        extensions: crate::extensions::source_extensions_from_model(&config)?,
        empty_subsystem_command_interfaces: BTreeMap::new(),
    })
}
fn edt_to_xml(
    source: &DirectorySource,
    options: &ConversionOptions,
    base_source: Option<&Path>,
    translation_proof: Option<&crate::DetachedFormTranslationProof>,
) -> Result<DirectoryConversion, EdtError> {
    source.require_project()?;
    let version = codec::options(options)?;
    let manifest = source
        .inventory
        .entry("DT-INF/PROJECT.PMF")
        .ok_or_else(|| EdtError::new("PROJECT.PMF missing"))?;
    let manifest_bytes = source.inventory.read_entry(manifest)?;
    let base = codec::project_version_bytes(&manifest_bytes, options, version)?;
    let descriptor = source
        .inventory
        .entry("src/Configuration/Configuration.mdo")
        .ok_or_else(|| EdtError::new("missing src/Configuration/Configuration.mdo"))?;
    let mut nature = None;
    for (index, entry) in source
        .inventory
        .entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| !entry.path.starts_with("src/"))
    {
        if codec::is_checked_project_control(&entry.path) {
            nature = nature.or(codec::validate_control(
                &entry.path,
                &source.inventory.read_entry(index)?,
            )?);
        } else if entry.path != crate::TRANSLATION_STORAGES_PATH
            && !codec::is_workspace_auxiliary(&entry.path)
            && !entry.path.starts_with(provenance::PREFIX)
            && !interfaces::is_edt_interface_path(&entry.path)
        {
            return Err(EdtError::new(format!(
                "{}: unknown EDT project control file",
                entry.path
            )));
        }
    }
    let owner = stage()?;
    let typed_source = source.inventory.sub_inventory("src/")?;
    let borrowed = if base.is_some() {
        BorrowedLanguages::read(&source.inventory.read_entry(descriptor)?)?
    } else {
        BorrowedLanguages::default()
    };
    let common_modules = if base.is_some() {
        BorrowedCommonModules::read(
            typed_source.entries.iter().map(|entry| entry.path.as_str()),
            &typed_source.root,
        )?
    } else {
        BorrowedCommonModules::default()
    };
    let descriptors = if base.is_some() {
        BorrowedDescriptors::read(
            typed_source.entries.iter().map(|entry| entry.path.as_str()),
            &typed_source.root,
            version,
        )?
    } else {
        BorrowedDescriptors::default()
    };
    let charts = if base.is_none() {
        crate::cct_folders::prepare(
            typed_source.entries.iter().map(|e| e.path.as_str()),
            &typed_source.root,
        )?
    } else {
        Default::default()
    };
    let typed_source = if borrowed.codec_input.is_some()
        || !charts.is_empty()
        || !common_modules.is_empty()
        || !descriptors.is_empty()
    {
        let project = owner.path().join("typed-extension");
        let control = project.join("DT-INF");
        fs::create_dir_all(&control).map_err(EdtError::source)?;
        fs::write(control.join("PROJECT.PMF"), &manifest_bytes).map_err(EdtError::source)?;
        let destination = project.join("src");
        typed_source.copy_to(&destination)?;
        if let Some(bytes) = &borrowed.codec_input {
            fs::write(destination.join(borrowed_languages::CONFIGURATION), bytes)
                .map_err(EdtError::source)?;
        }
        common_modules.write_codec_input(&destination)?;
        descriptors.write_codec_input(&destination)?;
        for (path, bytes) in charts {
            fs::write(destination.join(path), bytes).map_err(EdtError::source)?;
        }
        Inventory::scan_with_hint(&destination, &typed_source)?
    } else {
        typed_source
    };
    let mut config = read_config(Format::Edt, &typed_source, version)?;
    codec::validate_project_root(base, nature, &config)?;
    let iface_files =
        interfaces::collect_from_inventory(&source.inventory, interfaces::EDT_PREFIX)?;
    let rebuilt = render_with_interfaces(
        Format::Edt,
        &config,
        &owner.path().join("rebuilt"),
        version,
        &iface_files,
    )?;
    let mut files = accounting(
        &typed_source,
        &rebuilt,
        Format::Edt,
        version,
        &std::collections::BTreeSet::new(),
    )?;
    for file in &mut files {
        file.path = format!("src/{}", file.path);
    }
    files.extend(
        source
            .inventory
            .entries
            .iter()
            .filter(|entry| !entry.path.starts_with("src/"))
            .map(|entry| DirectoryFileAccounting {
                path: entry.path.clone(),
                disposition: Disposition::Converted,
            }),
    );
    cleanup_stage(&rebuilt.root)?;
    files.extend(
        descriptors
            .consumed_asset_paths()
            .map(|path| DirectoryFileAccounting {
                path: format!("src/{path}"),
                disposition: Disposition::Converted,
            }),
    );
    let output = match restore(&source.inventory, options, &config)? {
        Some(original) => {
            if base.is_some() {
                return Err(EdtError::new(
                    "retained Designer provenance is unsupported for EDT extensions",
                ));
            }
            let original_config = read_config(Format::Designer, &original, version)?;
            let original_ifaces =
                interfaces::collect_from_inventory(&original, interfaces::DESIGNER_PREFIX)?;
            let original_rebuilt = render_with_interfaces(
                Format::Designer,
                &original_config,
                &owner.path().join("original-rebuilt"),
                version,
                &original_ifaces,
            )?;
            let forms = native_body_closure(&original_config, &original_rebuilt, version)?;
            accounting(
                &original,
                &original_rebuilt,
                Format::Designer,
                version,
                &forms,
            )?;
            if provenance::semantic_digest(&original_config)?
                != provenance::semantic_digest(&config)?
                || original_ifaces != iface_files
            {
                return Err(EdtError::new(
                    "retained original XML disagrees with current typed EDT semantics",
                ));
            }
            cleanup_stage(&original_rebuilt.root)?;
            original.copy_to(&owner.path().join("restored"))?
        }
        None => {
            codec::project_designer_defaults(&mut config, version, &typed_source.root)?;
            codec::project_designer_root_event_order(&mut config);
            let destination = owner.path().join("rendered");
            if base.is_some() {
                write_with_interfaces(
                    Format::Designer,
                    &config,
                    &destination,
                    version,
                    &iface_files,
                )?;
                borrowed.write_designer(&destination)?;
                common_modules.write_designer(&destination)?;
                descriptors.write_designer(
                    &destination,
                    version,
                    base_source,
                    translation_proof,
                )?;
                if version == FormatVersion::new(2, 20) {
                    crate::dcs_defaults::write_in_dir(&destination)?;
                }
                Inventory::scan(&destination)?
            } else {
                render_with_interfaces(
                    Format::Designer,
                    &config,
                    &destination,
                    version,
                    &iface_files,
                )?
            }
        }
    };
    let canonical = codec::canonical_inventory_with_policy(
        &output,
        options,
        ibcmd_core::source_policy::SourceOperationPolicy::source_operation(),
    )?;
    source.inventory.verify()?;
    output.verify()?;
    Ok(DirectoryConversion {
        _owner: owner,
        output,
        canonical,
        accounting: files,
        extensions: crate::extensions::source_extensions_from_model(&config)?,
        empty_subsystem_command_interfaces: descriptors.into_empty_command_interfaces(),
    })
}
fn retain(
    original: &Inventory,
    generated: &Inventory,
    options: &ConversionOptions,
    config: &Configuration,
) -> Result<(), EdtError> {
    let manifest = provenance::Manifest {
        version: 1,
        edt_version: options.edt_version.clone(),
        xml_dialect: options.xml_dialect.clone(),
        runtime_version: options.runtime_version.clone(),
        semantics: provenance::semantic_digest(config)?,
        generated: generated.hashes(),
        original: original.hashes(),
    };
    let directory = generated.root.join(".ibcmd-provenance");
    fs::create_dir(&directory).map_err(EdtError::source)?;
    original.copy_to(&directory.join("xml"))?;
    fs::write(
        generated.root.join(provenance::MANIFEST),
        serde_json::to_vec_pretty(&manifest).map_err(EdtError::source)?,
    )
    .map_err(EdtError::source)
}
fn restore(
    project: &Inventory,
    options: &ConversionOptions,
    config: &Configuration,
) -> Result<Option<Inventory>, EdtError> {
    let Some(index) = project.entry(provenance::MANIFEST) else {
        if project
            .entries
            .iter()
            .any(|entry| entry.path.starts_with(provenance::PREFIX))
        {
            return Err(EdtError::new("provenance payload exists without manifest"));
        }
        return Ok(None);
    };
    let manifest: provenance::Manifest =
        serde_json::from_slice(&project.read_entry(index)?).map_err(EdtError::source)?;
    if manifest.version != 1
        || manifest.edt_version != options.edt_version
        || manifest.xml_dialect != options.xml_dialect
        || manifest.runtime_version != options.runtime_version
    {
        return Err(EdtError::new(
            "provenance profile differs from requested conversion; remove provenance for typed conversion",
        ));
    }
    let generated = project
        .entries
        .iter()
        .filter(|entry| provenance::affects_snapshot(&entry.path))
        .map(|entry| (entry.path.clone(), disk::hex(entry.digest)))
        .collect::<std::collections::BTreeMap<_, _>>();
    if generated != manifest.generated || provenance::semantic_digest(config)? != manifest.semantics
    {
        return Err(EdtError::new(
            "stale provenance: EDT files changed; refusing to restore original XML. Remove .ibcmd-provenance for typed conversion",
        ));
    }
    let original = Inventory::scan(&project.root.join(".ibcmd-provenance/xml"))?;
    if original.hashes() != manifest.original
        || project
            .entries
            .iter()
            .filter(|entry| entry.path.starts_with(provenance::PREFIX))
            .count()
            != original.entries.len() + 1
    {
        return Err(EdtError::new(
            "provenance payload inventory/digest mismatch",
        ));
    }
    Ok(Some(original))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn final_stage_tampering_cannot_publish_and_existing_destination_stays_untouched() {
        for action in 0..4 {
            let owner = stage().unwrap();
            let root = owner.path().join("output");
            fs::create_dir(&root).unwrap();
            fs::write(root.join("body.bin"), b"1234").unwrap();
            let inventory = Inventory::scan(&root).unwrap();
            let destination_owner = stage().unwrap();
            let destination = destination_owner.path().join("published");
            let conversion = DirectoryConversion {
                _owner: owner,
                output: inventory,
                canonical: CanonicalConfiguration::new(Vec::new()).unwrap(),
                accounting: Vec::new(),
                extensions: Vec::new(),
                empty_subsystem_command_interfaces: BTreeMap::new(),
            };
            match action {
                0 => fs::write(root.join("body.bin"), b"4321").unwrap(),
                1 => fs::remove_file(root.join("body.bin")).unwrap(),
                2 => fs::write(root.join("extra.bin"), b"extra").unwrap(),
                _ => {
                    fs::create_dir(&destination).unwrap();
                    fs::write(destination.join("existing.bin"), b"keep").unwrap();
                }
            }
            assert!(conversion.publish_new(&destination).is_err());
            if action == 3 {
                assert_eq!(fs::read(destination.join("existing.bin")).unwrap(), b"keep");
                assert!(!destination.join("body.bin").exists());
            } else {
                assert!(!destination.exists());
            }
        }
    }
}

#[cfg(test)]
mod module_scaffold_encoder_tests {
    use super::*;
    use morph1c_core::ir::{
        FormBody, MetadataObject, NamedFormBody, ObjectKind, PropertyValue, Token, Uuid,
    };
    use morph1c_pipeline::ConvertOptions;

    #[test]
    fn module_scaffold_actual_encoder_keeps_accounting_and_provenance_guards() {
        let root = tempfile::Builder::new()
            .prefix("ibcmd-scaffold-encoder-")
            .disable_cleanup(keep_fixtures())
            .tempdir()
            .unwrap();
        let root = root.path().to_path_buf();
        let text = include_str!("../tests/fixtures/form-module-scaffold/edt-lf.bsl");
        let native = include_bytes!("../tests/fixtures/form-module-scaffold/native-crlf.bsl");
        let (mut config, skipped) = morph1c_pipeline::read_config(
            Format::Designer,
            Path::new(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/subsystem-ci/src"
            )),
            &ConvertOptions::default(),
        )
        .unwrap();
        assert!(skipped.is_empty());
        let mut object =
            MetadataObject::new(ObjectKind::new("CommonForm"), "Witness", Uuid([0x37; 16]));
        let field = morph1c_core::spec::registry::spec_for("CommonForm")
            .unwrap()
            .fields()
            .iter()
            .find(|field| field.name == "formType")
            .unwrap()
            .id;
        object
            .properties
            .push((field, PropertyValue::Enum(Token::new("Managed"))));
        object.form_bodies.push(NamedFormBody {
            name: "Witness".into(),
            body: FormBody::new(),
            ordinary_body: None,
            module: Some(text.into()),
            help: vec![],
            help_resources: vec![],
        });
        config.objects.push(object);
        let source_path = root.join("native-source");
        morph1c_pipeline::write_config(Format::Designer, &config, &source_path).unwrap();
        let options = ConversionOptions {
            edt_version: "2025.2.3".into(),
            xml_dialect: "2.21".into(),
            runtime_version: Some("8.5.1".into()),
        };
        let source = read_directory_source(&source_path).unwrap();
        let generated = source.xml_to_edt(&options).unwrap();
        generated.verify().unwrap();
        let project_path = root.join("project");
        generated.publish_new(&project_path).unwrap();
        assert_eq!(
            fs::read(project_path.join("src/CommonForms/Witness/Module.bsl")).unwrap(),
            text.as_bytes()
        );
        // Copy without provenance; retain the original project and all source bytes.
        let plain = root.join("without-provenance");
        fn copy(from: &Path, to: &Path) {
            fs::create_dir(to).unwrap();
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                if entry.file_name() == ".ibcmd-provenance" {
                    continue;
                }
                let target = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy(&entry.path(), &target);
                } else {
                    fs::copy(entry.path(), target).unwrap();
                }
            }
        }
        copy(&project_path, &plain);
        let current = read_directory_project(&plain).unwrap();
        let converted = current.edt_to_xml(&options).unwrap();
        converted.verify().unwrap();
        let target = root.join("native-current");
        converted.publish_new(&target).unwrap();
        let module = "CommonForms/Witness/Ext/Form/Module.bsl";
        assert_eq!(fs::read(target.join(module)).unwrap(), native);
        assert_eq!(
            fs::read(plain.join("src/CommonForms/Witness/Module.bsl")).unwrap(),
            text.as_bytes()
        );
        // Full source/provenance branch must still recover native-origin LF exactly.
        let retained = read_directory_project(&project_path).unwrap();
        let restored = retained.edt_to_xml(&options).unwrap();
        restored.verify().unwrap();
        let returned = root.join("native-returned");
        restored.publish_new(&returned).unwrap();
        assert_eq!(
            fs::read(returned.join(module)).unwrap(),
            fs::read(source_path.join(module)).unwrap()
        );
        source.inventory.verify().unwrap();
        current.inventory.verify().unwrap();
        retained.inventory.verify().unwrap();
        assert!(source._owner.path().exists() && current._owner.path().exists());
    }
}
