use super::*;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub struct ReaderLimits {
    pub files: usize,
    pub directories: usize,
    pub depth: usize,
    pub asset_bytes: usize,
    pub total_bytes: usize,
}
impl Default for ReaderLimits {
    fn default() -> Self {
        Self {
            files: 65_536,
            directories: 65_536,
            depth: MAX_SOURCE_DEPTH,
            asset_bytes: ibcmd_core::asset::MAX_ASSET_BYTES,
            total_bytes: ibcmd_core::model::MAX_CONFIGURATION_RETAINED_BYTES,
        }
    }
}
impl ReaderLimits {
    /// The bootstrap exception only applies to candidate binary template paths.
    /// The compiler still has to confirm a matching BinaryData or AddIn owner.
    pub fn bootstrap_file_limit(self, path: &SourcePath) -> usize {
        if path.as_str().ends_with("/Ext/Template.bin") {
            self.asset_bytes
        } else {
            self.asset_bytes.min(MAX_SOURCE_FILE_BYTES)
        }
    }

    pub fn validate(self) -> Result<Self, SourceTreeError> {
        if self.files == 0
            || self.directories == 0
            || self.depth == 0
            || self.asset_bytes == 0
            || self.total_bytes == 0
        {
            return Err(SourceTreeError::InvalidLimits);
        }
        if self.files > MAX_SOURCE_FILES
            || self.directories > MAX_SOURCE_DIRECTORIES
            || self.depth > MAX_SOURCE_DEPTH
            || self.asset_bytes > MAX_SOURCE_FILE_BYTES
            || self.total_bytes > MAX_SOURCE_RETAINED_BYTES
        {
            return Err(SourceTreeError::InvalidLimits);
        }
        Ok(self)
    }
}
#[derive(Default)]
pub struct SourceTreeReader {
    limits: ReaderLimits,
}
impl SourceTreeReader {
    pub fn new(limits: ReaderLimits) -> Result<Self, SourceTreeError> {
        Ok(Self {
            limits: limits.validate()?,
        })
    }
    pub fn read(&self, root: impl AsRef<Path>) -> Result<SourceTree, SourceTreeError> {
        read_with_limits(root, self.limits, Intake::General)
    }

    /// Exclude the root export index before charging any source budgets.
    /// Other readers, including staged tree verification, see the entire inventory.
    pub fn read_cf_bootstrap(&self, root: impl AsRef<Path>) -> Result<SourceTree, SourceTreeError> {
        read_with_limits(root, self.limits, Intake::CfBootstrap)
    }
}
/// Oversized binary template. The open handle supplies the bytes at compilation,
/// without a second path lookup. The caller must consume exactly `size` bytes.
#[derive(Debug)]
pub struct BootstrapTemplate {
    pub path: SourcePath,
    pub size: usize,
    pub file: File,
}

/// Read ordinary configuration XML, retaining only the handles of binary
/// templates above the in-memory ceiling. Both groups share one inventory.
pub fn read_bootstrap_inventory(
    root: &Path,
    limits: ReaderLimits,
) -> Result<(SourceTree, Vec<BootstrapTemplate>), SourceTreeError> {
    if limits.asset_bytes > MAX_SOURCE_RETAINED_BYTES {
        return Err(SourceTreeError::InvalidLimits);
    }
    ReaderLimits {
        asset_bytes: limits.asset_bytes.min(MAX_SOURCE_FILE_BYTES),
        ..limits
    }
    .validate()?;
    let mut entries = Vec::new();
    let templates = walk_with_limits(root, limits, Intake::CfBootstrap, &mut |entry| {
        entries.push(entry);
        Ok(())
    })?;
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    let tree = SourceTree { entries };
    tree.validate_with_templates(&templates)?;
    Ok((tree, templates))
}

pub fn read_source_tree(root: impl AsRef<Path>) -> Result<SourceTree, SourceTreeError> {
    SourceTreeReader::default().read(root)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Intake {
    General,
    Strict,
    CfBootstrap,
}

fn read_with_limits(
    root: impl AsRef<Path>,
    limits: ReaderLimits,
    intake: Intake,
) -> Result<SourceTree, SourceTreeError> {
    let mut entries = Vec::new();
    walk_with_limits(root.as_ref(), limits, intake, &mut |entry| {
        entries.push(entry);
        Ok(())
    })?;
    SourceTree::new(entries)
}

/// Strict authored external intake: operational directories are refused rather
/// than skipped; every directory must contribute an inventoried file. Reuses
/// existing explicit reader/source-entry limits without introducing new quotas.
pub fn read_source_tree_strict(
    root: impl AsRef<Path>,
    limits: ReaderLimits,
) -> Result<SourceTree, SourceTreeError> {
    let mut entries = Vec::new();
    walk_strict(root.as_ref(), limits.validate()?, &mut |entry| {
        entries.push(entry);
        Ok(())
    })?;
    SourceTree::new(entries)
}
fn walk_strict(
    root: &Path,
    limits: ReaderLimits,
    accept: &mut impl FnMut(SourceEntry) -> Result<(), SourceTreeError>,
) -> Result<(), SourceTreeError> {
    let metadata = fs::symlink_metadata(root)?;
    if !metadata.is_dir() || redirect(&metadata) {
        return Err(SourceTreeError::UnsafePath(root.display().to_string()));
    }
    let mut state = State {
        limits,
        total: 0,
        dirs: 1,
        files: 0,
        templates: Vec::new(),
        intake: Intake::Strict,
    };
    visit(root, root, 0, &mut state, accept)
}
fn redirect(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
fn strict_open(path: &Path) -> Result<File, SourceTreeError> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Retain current regular bytes; neither writers nor deletion are shared.
        options.custom_flags(0x00200000).share_mode(1);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || redirect(&metadata) {
        return Err(SourceTreeError::UnsafePath(path.display().to_string()));
    }
    Ok(file)
}

// Validate a staged tree one file at a time. Re-reading the complete inventory
// would retain a second copy of every payload just before publication.
pub(super) fn verify_with_limits(
    root: &Path,
    expected: &SourceTree,
    limits: ReaderLimits,
) -> Result<(), SourceTreeError> {
    let mut remaining = expected
        .entries()
        .iter()
        .map(|entry| (entry.path().as_str(), entry))
        .collect::<BTreeMap<_, _>>();
    let mismatch = || SourceTreeError::PathConflict {
        first: SourcePath::new("staging").expect("fixed safe path"),
        second: SourcePath::new("tree").expect("fixed safe path"),
    };
    walk_with_limits(root, limits, Intake::General, &mut |entry| {
        let original = remaining
            .remove(entry.path().as_str())
            .ok_or_else(mismatch)?;
        if &entry != original {
            return Err(mismatch());
        }
        Ok(())
    })?;
    if !remaining.is_empty() {
        return Err(mismatch());
    }
    Ok(())
}

fn walk_with_limits(
    root: &Path,
    limits: ReaderLimits,
    intake: Intake,
    accept: &mut impl FnMut(SourceEntry) -> Result<(), SourceTreeError>,
) -> Result<Vec<BootstrapTemplate>, SourceTreeError> {
    let m = fs::symlink_metadata(root)?;
    if !m.file_type().is_dir() || m.file_type().is_symlink() {
        return Err(SourceTreeError::UnsafePath(root.display().to_string()));
    }
    let mut state = State {
        limits,
        total: 0,
        dirs: 1,
        files: 0,
        templates: Vec::new(),
        intake,
    };
    visit(root, root, 0, &mut state, accept)?;
    Ok(state.templates)
}
struct State {
    templates: Vec<BootstrapTemplate>,
    limits: ReaderLimits,
    total: usize,
    dirs: usize,
    files: usize,
    intake: Intake,
}
fn visit(
    root: &Path,
    dir: &Path,
    depth: usize,
    s: &mut State,
    accept: &mut impl FnMut(SourceEntry) -> Result<(), SourceTreeError>,
) -> Result<(), SourceTreeError> {
    if depth > s.limits.depth {
        return Err(SourceTreeError::DepthExceeded);
    }
    if s.intake == Intake::Strict {
        let metadata = fs::symlink_metadata(dir)?;
        if !metadata.is_dir() || redirect(&metadata) {
            return Err(SourceTreeError::UnsafePath(dir.display().to_string()));
        }
    }
    let mut es = Vec::new();
    for item in fs::read_dir(dir)? {
        let e = item?;
        let ty = e.file_type()?;
        let n = e.file_name();
        let n = n
            .to_str()
            .ok_or_else(|| SourceTreeError::UnsafePath("non-UTF8 filename".into()))?;
        if n.contains('\\') {
            return Err(SourceTreeError::UnsafePath(n.into()));
        }
        let entry_path = e.path();
        let parent_resource = entry_path
            .strip_prefix(root)
            .ok()
            .and_then(|p| p.to_str())
            .is_some_and(|p| parent_configuration_resource(&p.replace('\\', "/")));
        if s.intake != Intake::Strict
            && !parent_resource
            && matches!(n, ".git" | "target" | ".idea" | ".vscode")
        {
            continue;
        }
        if ty.is_symlink()
            || (!ty.is_file() && !ty.is_dir())
            || s.intake == Intake::Strict && redirect(&fs::symlink_metadata(&entry_path)?)
        {
            return Err(SourceTreeError::UnsafePath(e.path().display().to_string()));
        }
        if depth == 0 && n == OVERWRITE_PENDING {
            return Err(SourceTreeError::UnsafePath(format!(
                "interrupted or active CF overwrite at {}. {OVERWRITE_RECOVERY}",
                entry_path.display()
            )));
        }
        if depth == 0
            && ty.is_dir()
            && (is_export_scratch(n) || s.intake == Intake::CfBootstrap && n == INDEX_DIR)
        {
            if s.intake != Intake::CfBootstrap || redirect(&fs::symlink_metadata(&entry_path)?) {
                return Err(SourceTreeError::UnsafePath(
                    entry_path.display().to_string(),
                ));
            }
            continue;
        }
        if ty.is_dir() {
            s.dirs += 1;
            if s.dirs > s.limits.directories {
                return Err(SourceTreeError::TooManyDirectories);
            }
        } else {
            s.files += 1;
            if s.files > s.limits.files {
                return Err(SourceTreeError::TooManyFiles);
            }
        }
        es.push((e, ty));
    }
    if s.intake == Intake::Strict && dir != root && es.is_empty() {
        return Err(SourceTreeError::UnsafePath(dir.display().to_string()));
    }
    es.sort_by_key(|(entry, _)| entry.file_name());
    for (e, ty) in es {
        if ty.is_dir() {
            visit(root, &e.path(), depth + 1, s, accept)?
        } else {
            let entry_path = e.path();
            let relative = entry_path
                .strip_prefix(root)
                .map_err(|_| SourceTreeError::UnsafePath("outside root".into()))?;
            let parts = relative
                .components()
                .map(|x| {
                    x.as_os_str()
                        .to_str()
                        .ok_or_else(|| SourceTreeError::UnsafePath("non-UTF8".into()))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let path = SourcePath::new(parts.join("/"))?;
            let announced = usize::try_from(e.metadata()?.len()).map_err(|_| {
                SourceTreeError::AssetTooLarge {
                    path: path.clone(),
                    actual: usize::MAX,
                }
            })?;
            let file_limit = if s.intake == Intake::CfBootstrap {
                s.limits.bootstrap_file_limit(&path)
            } else {
                s.limits.asset_bytes
            };
            let check_size = |size| {
                if size > file_limit {
                    return Err(SourceTreeError::AssetTooLarge {
                        path: path.clone(),
                        actual: size,
                    });
                }
                let actual = s
                    .total
                    .checked_add(size)
                    .ok_or(SourceTreeError::TotalTooLarge)?;
                if actual > s.limits.total_bytes {
                    return Err(SourceTreeError::ReadTotalTooLarge {
                        path: path.clone(),
                        actual,
                        limit: s.limits.total_bytes,
                    });
                }
                Ok(actual)
            };
            let total = check_size(announced)?;
            if announced > MAX_SOURCE_FILE_BYTES {
                // Only the explicit bootstrap budget can reach this branch.
                let file = strict_open(&entry_path)?;
                s.templates.push(BootstrapTemplate {
                    path,
                    file,
                    size: announced,
                });
                s.total = total;
                continue;
            }
            let remaining = s.limits.total_bytes - s.total;
            let read_limit = file_limit.min(remaining).min(MAX_SOURCE_FILE_BYTES);
            let f = if s.intake == Intake::Strict {
                strict_open(&e.path())?
            } else {
                File::open(e.path())?
            };
            let mut bytes = Vec::with_capacity(announced.min(read_limit));
            f.take((read_limit + 1) as u64).read_to_end(&mut bytes)?;
            s.total = check_size(bytes.len())?;
            // Use the same streaming body validation and descriptor identity
            // rules for both disk inventories and entries built by adapters.
            accept(SourceEntry::from_bytes(path, bytes)?)?;
        }
    }
    Ok(())
}
pub(crate) fn parent_configuration_resource(path: &str) -> bool {
    let path = path.strip_prefix(".ibcmd-provenance/xml/").unwrap_or(path);
    [
        "Ext/ParentConfigurations/",
        "Configuration/ParentConfigurations/",
        "src/Configuration/ParentConfigurations/",
    ]
    .iter()
    .any(|prefix| {
        path.strip_prefix(prefix)
            .is_some_and(|relative| !relative.is_empty())
    })
}

pub(crate) fn classify(p: &str) -> SourceKind {
    if parent_configuration_resource(p) {
        return SourceKind::Binary;
    }
    let l = p.to_ascii_lowercase();
    let e = l.rsplit('.').next().unwrap_or("");
    if l == "configuration.xml" {
        SourceKind::ConfigurationRoot
    } else if e == "bsl" {
        SourceKind::Module
    } else if l.contains("/forms/") || l.ends_with("/form.xml") {
        SourceKind::Form
    } else if l.contains("/templates/") || l.ends_with("/template.xml") || e == "mxl" {
        SourceKind::Template
    } else if e == "xml" {
        if l.starts_with("ext/")
            || l.contains("/ext/")
            || l.split('/').any(|x| {
                matches!(
                    x,
                    "catalogs"
                        | "documents"
                        | "informationregisters"
                        | "accumulationregisters"
                        | "accountingregisters"
                        | "calculationregisters"
                        | "chartsofcharacteristictypes"
                        | "chartsofaccounts"
                        | "chartsofcalculationtypes"
                        | "chartsofcalculationregisters"
                        | "commonmodules"
                        | "commonforms"
                        | "commonpictures"
                        | "commontemplates"
                        | "commonattributes"
                        | "commandgroups"
                        | "documentjournals"
                        | "reports"
                        | "dataprocessors"
                        | "enums"
                        | "exchangeplans"
                        | "eventsubscriptions"
                        | "filtercriteria"
                        | "functionaloptions"
                        | "functionaloptionsparameters"
                        | "httpservices"
                        | "languages"
                        | "scheduledjobs"
                        | "sessionparameters"
                        | "settingsstorages"
                        | "styleitems"
                        | "styles"
                        | "subsystems"
                        | "roles"
                        | "commoncommands"
                        | "businessprocesses"
                        | "bots"
                        | "definedtypes"
                        | "tasks"
                        | "constants"
                        | "documentnumerators"
                        | "integrationservices"
                        | "sequences"
                        | "webservices"
                        | "wsreferences"
                        | "xdtopackages"
                )
            })
        {
            SourceKind::MetadataXml
        } else {
            SourceKind::OtherXml
        }
    } else if matches!(
        e,
        "bin" | "png" | "jpg" | "jpeg" | "gif" | "ico" | "svg" | "zip"
    ) {
        SourceKind::Binary
    } else {
        SourceKind::Other
    }
}
// Complete grammar is already checked by inspect_slice. Identity uses only
// root/direct-child attributes, so it never needs a body DOM for large Rights
// or other source sidecars classified alongside metadata descriptors.
pub(crate) fn derive_uuid_from_bytes(
    path: &SourcePath,
    bytes: &[u8],
) -> Result<Option<ObjectUuid>, SourceTreeError> {
    derive_uuid_from_reader(path, bytes)
}

pub(crate) fn derive_uuid_from_reader<R: std::io::BufRead>(
    path: &SourcePath,
    input: R,
) -> Result<Option<ObjectUuid>, SourceTreeError> {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_reader(input);
    let mut buffer = Vec::new();
    let mut depth = 0usize;
    let mut count = 0usize;
    let mut candidate = None;
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|e| SourceTreeError::Xml {
                path: path.clone(),
                message: e.to_string(),
            })?;
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                if depth <= 1 {
                    for a in e.attributes() {
                        let a = a.map_err(|e| SourceTreeError::Xml {
                            path: path.clone(),
                            message: e.to_string(),
                        })?;
                        let key = a.key.as_ref();
                        if key == b"xmlns" || key.starts_with(b"xmlns:") {
                            continue;
                        }
                        if key
                            .rsplit(|b| *b == b':')
                            .next()
                            .unwrap_or(key)
                            .eq_ignore_ascii_case(b"uuid")
                        {
                            let value =
                                a.decode_and_unescape_value(reader.decoder()).map_err(|e| {
                                    SourceTreeError::Xml {
                                        path: path.clone(),
                                        message: e.to_string(),
                                    }
                                })?;
                            let uuid = ObjectUuid::parse(&value)
                                .map_err(|_| SourceTreeError::InvalidUuid { path: path.clone() })?;
                            count += 1;
                            candidate = Some(uuid);
                        }
                    }
                    if depth == 0 && count > 0 {
                        return if count == 1 {
                            Ok(candidate)
                        } else {
                            Err(SourceTreeError::AmbiguousUuid { path: path.clone() })
                        };
                    }
                }
                if matches!(event, Event::Start(_)) {
                    depth += 1;
                }
            }
            Event::End(_) => depth -= 1,
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    if count > 1 {
        Err(SourceTreeError::AmbiguousUuid { path: path.clone() })
    } else {
        Ok(candidate)
    }
}

#[cfg(test)]
pub(crate) fn derive_uuid(
    path: &SourcePath,
    d: &crate::XmlDocument,
) -> Result<Option<ObjectUuid>, SourceTreeError> {
    let collect = |e: &crate::XmlElement| -> Result<Vec<ObjectUuid>, SourceTreeError> {
        let mut candidates = vec![];
        for a in e.attributes() {
            if matches!(a.kind(),crate::AttributeKind::Ordinary(q)if q.local().eq_ignore_ascii_case("uuid"))
            {
                candidates.push(
                    ObjectUuid::parse(a.value())
                        .map_err(|_| SourceTreeError::InvalidUuid { path: path.clone() })?,
                );
            }
        }
        Ok(candidates)
    };
    let root = collect(d.root())?;
    if root.len() > 1 {
        return Err(SourceTreeError::AmbiguousUuid { path: path.clone() });
    }
    if let Some(uuid) = root.first() {
        return Ok(Some(*uuid));
    }
    let mut candidates = vec![];
    for e in d.root().children().iter().filter_map(|n| {
        if let crate::XmlNode::Element(e) = n {
            Some(e)
        } else {
            None
        }
    }) {
        candidates.extend(collect(e)?);
    }
    match candidates.len() {
        0 => Ok(None),
        1 => Ok(Some(candidates[0])),
        _ => Err(SourceTreeError::AmbiguousUuid { path: path.clone() }),
    }
}
