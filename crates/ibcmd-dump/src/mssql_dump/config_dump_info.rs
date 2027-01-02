use super::*;
use std::sync::Mutex;
use uuid::Uuid;

const CONFIG_DUMP_INFO_FILE_NAME: &str = ibcmd_xml::config_dump_info::FILE_NAME;
/// Service names a `Config` table's `versions` row may embed inside its own
/// blob content (see [`VersionsBlobOrigin`]), and which are therefore stripped
/// from the parsed entry list.
const VERSIONS_EMBEDDED_SERVICE_NAMES: [&str; 3] = ["root", "version", "versions"];

/// Storage records that stand beside the per-object ones and carry no
/// metadata object of their own, so the `versions` inventory does not list
/// them and the export writes no file for them.
///
/// `deleted` is the fourth, and it appears only in a .cf the platform itself
/// saved: `ibcmd infobase config save` writes it (4 unpacked bytes, content
/// `0`), while none of the five vendor distributions on hand carries it at
/// all -- УТ 11.5.27.75, БСП демо 3.1.12.297, ERP УХ 3.2.12.6 and both ERP УХ
/// mini-configurations have zero elements by that name. The platform's own
/// export of such an infobase writes no `deleted` file either. Counting it as
/// an object with no version entry failed the whole export of every .cf the
/// platform saves -- which is every .cf a purpose-built seed configuration
/// can produce.
const MANIFEST_SERVICE_NAMES: [&str; 3] = ["root", "version", "versions"];

/// A service record that is present in some images and absent in others, so it
/// is taken *out of* the comparison rather than required by it -- the same
/// treatment [`is_dynamic_update_entry`] gets, and for the same reason.
///
/// `ibcmd infobase config save` writes it (4 unpacked bytes, content `0`);
/// none of the five vendor distributions on hand carries it at all -- УТ
/// 11.5.27.75, БСП демо 3.1.12.297, ERP УХ 3.2.12.6 and both ERP УХ
/// mini-configurations have zero elements by that name -- and the platform's
/// own export writes no file for it either way. Requiring it would fail every
/// vendor .cf; counting it as an object with no version entry failed every
/// .cf the platform saves, and so every purpose-built seed configuration.
const OPTIONAL_SERVICE_NAME: &str = "deleted";
/// Dynamic publication marker written beside object rows. It is service
/// state, is absent from the versions object inventory, and has no source
/// projection.
pub(super) const DYNAMIC_UPDATE_SERVICE_NAME: &str = "DynamicallyUpdated";

/// The Configuration object's own metadata text always embeds a `{1,0,...}`
/// header reference to its (thick-client) `CommandInterface` sub-object at
/// this fixed, well-known uuid — confirmed identical across three
/// independent native-evidence corpora (T1/T2/T3,
/// `scratchpad/evidence-batch/session12`), each reusing the owning
/// Configuration's own display name as the embedded header's name. Unlike
/// `ClientApplicationInterface` (embedded at `{uuid}.b`, which *does* get
/// its own row and canonical reference when customized), an uncustomized
/// `CommandInterface` never gets a row of its own, so it is unresolvable via
/// `object_refs` — and it never appears as a `<Metadata>` entry in any of
/// the three corpora's native ConfigDumpInfo.xml. Skipping it here mirrors
/// that observed, evidence-backed native behavior exactly, the same way
/// `configuration_module_groups` already skips other well-known aggregate
/// references that don't correspond to their own exportable child object.
const CONFIGURATION_COMMAND_INTERFACE_UUID: &str = "00000000-0000-0000-0000-000000000002";

pub(super) fn is_configuration_alias(id: &str, object_refs: &BTreeMap<String, String>) -> bool {
    id == CONFIGURATION_COMMAND_INTERFACE_UUID
        && !object_refs.contains_key(id)
        && configuration_top_level_reference(object_refs).is_some()
}

/// Where the raw `versions` row/record came from, since its *content* shape
/// differs by source even though `validate_versions_inventory`'s separate
/// manifest-membership check (are `root`/`version`/`versions` present as
/// their own rows/records alongside the per-object ids?) holds for both.
///
/// The `versions` row of a `Config` table (and of `ConfigSave`) comes in two
/// shapes. The one a configuration loaded from a distribution carries embeds
/// `root`, `version`, and `versions` as extra name/uuid pairs *inside* its own
/// blob content, in addition to those three existing as separate rows, and
/// declares the number of its pairs. The one the platform's own import stages,
/// and an apply of it leaves behind, has no such pairs and a declared count
/// that is not kept up to date: 9 834 for 9 836 pairs in a native stage of the
/// БСП demo, 9 835 or 9 836 for 9 836 or 9 837 in the databases an apply left
/// (measured on the 0.4 lab databases). The platform still reads all the pairs
/// -- the configuration it publishes has every object they name -- but lists
/// only the first `count` of them in `ConfigDumpInfo.xml`, so a `Config` row's
/// reader keeps them all and marks those ([`ConfigVersionEntry::counted`]).
///
/// A CF archive's `versions` storage element can omit service pairs too --
/// confirmed by decoding the `versions` element's content against three
/// independent native-evidence corpora (T1/T2/T3,
/// `scratchpad/evidence-batch/session12`): each has `root`/`version`/`versions`
/// as their own top-level storage records (verified via `cf inspect`), but the
/// `versions` element's own parsed pairs are exclusively per-object uuid keys,
/// never those three names. Like `Config.versions`, native CF archives produced
/// by both 8.3.27.2214 and 8.5.1.1529 can also carry an uncounted tail whose
/// declared pair count lags behind the actual pair count (measured on 5 of 227
/// native coverage archives: `48` for `49` in `8.3.27.2214/corpus-managed-forms`,
/// `828` for `829` in `8.3.27.2214/corpus-owned-observed-scalars`, `4228` for
/// `4230` in `8.5.1.1529/combined`, `449` for `450` in
/// `8.5.1.1529/corpus-form-observed-scalars`, and `896` for `897` in
/// `8.5.1.1529/corpus-owned-observed-scalars`). Both origins therefore keep all
/// pairs and mark the first `count` as [`ConfigVersionEntry::counted`].
/// Native CF load expands the inventory and gives the remaining rows nil
/// stamps. XML 2.20 and 2.21 omit configVersion for them. XML 2.22
/// uses blob identities. A database with a short count omits the rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum VersionsBlobOrigin {
    MssqlConfigTable,
    CfStorageImage,
    /// A configuration extension (.cfe): no `versions` entry, but its
    /// `configinfo` lists every entry with a SHA-1 (base64) whose hex is the
    /// `configVersion` 8.3.27.2214 writes (ИТК x3, fixture `test_extension`).
    ExtensionConfigInfo,
}

impl VersionsBlobOrigin {
    /// The service entries the storage keeps beside the versioned ones.
    const fn service_names(self) -> &'static [&'static str] {
        match self {
            Self::MssqlConfigTable | Self::CfStorageImage => &MANIFEST_SERVICE_NAMES,
            Self::ExtensionConfigInfo => &EXTENSION_SERVICE_NAMES,
        }
    }
}

const EXTENSION_SERVICE_NAMES: [&str; 1] = ["configinfo"];

struct ConfigVersionEntry {
    id: String,
    /// The stored stamp as 40 hex digits, before projection to XML.
    version: String,
    /// Whether the pair falls within the declared count in serialized order.
    /// The effect on the exported inventory depends on [`VersionsBlobOrigin`].
    counted: bool,
}

impl ConfigVersionEntry {
    fn into_export_pair(self, origin: VersionsBlobOrigin) -> (String, String) {
        if origin != VersionsBlobOrigin::ExtensionConfigInfo
            && (!self.counted || self.version == NIL_CONFIG_VERSION)
        {
            (self.id, String::new())
        } else {
            (self.id, self.version)
        }
    }
}

/// Native 8.5.4 CF load fills missing versions with the first 16 bytes
/// of the object-store blob OID. The header counts inflated bytes.
fn cf_blob_stamp(row: &ConfigRow) -> Result<String> {
    use sha1::{Digest, Sha1};

    let plain = inflate_raw_deflate(&row.binary_bytes()?)
        .with_context(|| format!("cannot derive configVersion for {}", row.file_name))?;
    let oid: [u8; 20] = Sha1::new()
        .chain_update(format!("blob {}\0", plain.len()).as_bytes())
        .chain_update(&plain)
        .finalize()
        .into();
    let prefix = oid.first_chunk::<16>().expect("20-byte blob OID");
    Ok(config_version(Uuid::from_bytes_le(*prefix)))
}

const NIL_CONFIG_VERSION: &str = "0000000000000000000000000000000000000000";

use ibcmd_xml::config_dump_info::{
    ConfigDumpInfo, Entry as ConfigDumpMetadata, NativeVersion, Part as ConfigDumpChildMetadata,
};

pub(super) struct ConfigDumpInfoInventory<'a> {
    pub(super) cf_rows: Option<&'a BTreeMap<&'a str, &'a ConfigRow>>,
    pub(super) emitted_rows: &'a [MssqlDumpRowManifest],
    pub(super) orphans: &'a OrphanDescriptors,
    pub(super) file_names: &'a BTreeSet<String>,
    pub(super) metadata_texts: &'a [MetadataTextRow],
    pub(super) eds_export: Option<&'a super::eds_export::EdsExport<'a>>,
    pub(super) object_refs: &'a BTreeMap<String, String>,
    pub(super) form_refs: &'a BTreeMap<String, FormSourceReference>,
    pub(super) template_refs: &'a BTreeMap<String, TemplateSourceReference>,
    pub(super) subsystem_refs: &'a BTreeMap<String, SubsystemSourceReference>,
    pub(super) module_text_paths: &'a BTreeMap<String, PathBuf>,
    pub(super) source_assets: &'a BTreeMap<String, SourceAsset>,
    pub(super) emitted_source_asset_paths: &'a BTreeMap<String, PathBuf>,
    pub(super) configuration_module_groups: &'a BTreeSet<String>,
}

/// How [`write_config_dump_info`] responds when the decoded inventory cannot
/// canonically route every versioned entry.
///
/// Full configuration snapshots require every route. Detached projections
/// and speculative child lookups may instead signal that a complete
/// inventory is unavailable using [`Self::Skip`].
/// Structural corruption (an undecodable/mismatched `versions` blob,
/// duplicate metadata names) stays a hard error under both policies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ConfigDumpInfoPartialInventoryPolicy {
    Fail,
    Skip,
}

pub(super) struct WrittenInventory {
    pub(super) warnings: Vec<String>,
    pub(super) omitted: BTreeSet<String>,
}

/// Returns None for a skipped partial inventory.
pub(super) fn write_config_dump_info(
    output: &OutputWriter,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
    versions_blob: &[u8],
    versions_blob_origin: VersionsBlobOrigin,
    partial_inventory_policy: ConfigDumpInfoPartialInventoryPolicy,
    inventory: ConfigDumpInfoInventory<'_>,
) -> Result<Option<WrittenInventory>> {
    let versions = without_unstored_nil_versions(
        export_versions(versions_blob, versions_blob_origin)?,
        inventory.file_names,
    );
    validate_versions_inventory(&versions, inventory.file_names, versions_blob_origin)?;
    write_config_dump_info_entries(
        output,
        output_dir,
        source_version,
        versions,
        versions_blob_origin,
        partial_inventory_policy,
        inventory,
    )
}

/// `ConfigDumpInfo.xml` of an extension: the entries are the CAS rows, stamped
/// with the SHA-1 of their packed bytes (the digest the CAS manifest holds).
pub(super) fn write_extension_config_dump_info(
    output: &OutputWriter,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
    packed_sha1: &BTreeMap<String, [u8; 20]>,
    partial_inventory_policy: ConfigDumpInfoPartialInventoryPolicy,
    inventory: ConfigDumpInfoInventory<'_>,
) -> Result<bool> {
    let rows = inventory
        .file_names
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let versioned = packed_sha1
        .keys()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    if rows != versioned {
        bail!(
            "extension storage rows and their CAS digests differ: {} rows, {} digests",
            rows.len(),
            versioned.len()
        );
    }
    let versions = packed_sha1
        .iter()
        .map(|(id, digest)| ConfigVersionEntry {
            id: id.clone(),
            version: digest.iter().map(|byte| format!("{byte:02x}")).collect(),
            counted: true,
        })
        .collect::<Vec<_>>();
    write_config_dump_info_entries(
        output,
        output_dir,
        source_version,
        versions,
        VersionsBlobOrigin::ExtensionConfigInfo,
        partial_inventory_policy,
        inventory,
    )
    .map(|written| written.is_some())
}

/// Every name `ConfigDumpInfo.xml` takes from the configuration's own
/// references rather than from a written file: the objects, forms, templates,
/// subsystems and defined types by id, and the configuration's own parts
/// (module groups, command interfaces). A row id it lacks is named by its
/// owner's reference and its role ([`config_dump_top_name`]).
///
/// The incremental export (`super::incremental`) reads the same names before
/// any row is converted, to tell an entry whose name moved (an owner renamed)
/// from one that stayed.
pub(super) fn canonical_reference_names(
    inventory: &ConfigDumpInfoInventory<'_>,
) -> Result<BTreeMap<String, String>> {
    let mut canonical_refs = inventory.object_refs.clone();
    for (id, form_ref) in inventory.form_refs {
        let name = form_source_reference_name(form_ref)
            .ok_or_else(|| anyhow!("form {id} has no canonical metadata reference"))?;
        canonical_refs.insert(id.clone(), name);
    }
    for (id, template_ref) in inventory.template_refs {
        let name = template_source_reference_name(template_ref)
            .ok_or_else(|| anyhow!("template {id} has no canonical metadata reference"))?;
        canonical_refs.insert(id.clone(), name);
    }
    for (id, subsystem_ref) in inventory.subsystem_refs {
        let name = subsystem_source_reference_name(subsystem_ref)
            .ok_or_else(|| anyhow!("subsystem {id} has no canonical metadata reference"))?;
        canonical_refs.insert(id.clone(), name);
    }
    for row in inventory.metadata_texts {
        if row.object_code == Some(0)
            && DefinedTypeIndexFields::from_row(row).is_some()
            && let Some(header) = row.header.as_ref()
        {
            canonical_refs.insert(
                row.file_name.clone(),
                format!("DefinedType.{}", header.name),
            );
        }
    }
    add_configuration_group_references(
        &mut canonical_refs,
        inventory.metadata_texts,
        inventory.configuration_module_groups,
    )?;
    if !canonical_refs.contains_key(CONFIGURATION_COMMAND_INTERFACE_UUID)
        && let Some(configuration_reference) =
            configuration_top_level_reference(inventory.object_refs)
    {
        canonical_refs.insert(
            CONFIGURATION_COMMAND_INTERFACE_UUID.to_owned(),
            configuration_reference.to_owned(),
        );
    }
    add_configuration_root_command_interface_references(
        &mut canonical_refs,
        inventory.configuration_module_groups,
        inventory.object_refs,
    );
    if let Some(eds) = inventory.eds_export {
        for row in inventory.metadata_texts {
            if let Some(name) = eds.reference_name(&row.file_name) {
                canonical_refs.insert(row.file_name.clone(), name.to_owned());
            }
        }
    }
    Ok(canonical_refs)
}

/// The parts of the rows (the nested `<Metadata>` of ConfigDumpInfo.xml:
/// attributes, tabular sections, commands, ...), (owner id, part id) -> name, as
/// [`write_config_dump_info`] lists them under the rows `version_ids`.
/// `None` when a part cannot be named.
///
/// The incremental export (`super::incremental`) compares them with the
/// base's: a part renamed is named in other objects' files whose rows keep
/// their version.
pub(super) fn child_reference_names(
    inventory: &ConfigDumpInfoInventory<'_>,
    canonical_refs: &BTreeMap<String, String>,
    version_ids: &BTreeSet<&str>,
) -> Result<Option<BTreeMap<(String, String), String>>> {
    Ok(build_config_dump_children(
        inventory.metadata_texts,
        inventory.object_refs,
        canonical_refs,
        version_ids,
        inventory.configuration_module_groups,
        inventory.eds_export,
        ConfigDumpInfoPartialInventoryPolicy::Skip,
    )?
    .map(|children| {
        children
            .into_iter()
            .flat_map(|(owner, parts)| {
                parts
                    .into_iter()
                    .map(move |(id, name)| ((owner.clone(), id), name))
            })
            .collect()
    }))
}

fn write_config_dump_info_entries(
    output: &OutputWriter,
    output_dir: &Path,
    source_version: InfobaseConfigSourceVersion,
    versions: Vec<ConfigVersionEntry>,
    origin: VersionsBlobOrigin,
    partial_inventory_policy: ConfigDumpInfoPartialInventoryPolicy,
    inventory: ConfigDumpInfoInventory<'_>,
) -> Result<Option<WrittenInventory>> {
    let canonical_refs = canonical_reference_names(&inventory)?;

    let version_ids = versions
        .iter()
        .map(|entry| entry.id.as_str())
        .collect::<BTreeSet<_>>();
    let Some(mut children_by_owner) = build_config_dump_children(
        inventory.metadata_texts,
        inventory.object_refs,
        &canonical_refs,
        &version_ids,
        inventory.configuration_module_groups,
        inventory.eds_export,
        partial_inventory_policy,
    )?
    else {
        return Ok(None);
    };

    let mut metadata = Vec::with_capacity(versions.len());
    let mut names = BTreeMap::<String, String>::new();
    let mut unresolved_top_routes = Vec::<String>::new();
    let mut omitted = BTreeSet::new();
    let mut uncounted = BTreeSet::new();
    let unknown_rows = inventory
        .emitted_rows
        .iter()
        .filter(|row| row.warning == Some(UNKNOWN_STORAGE_ROW))
        .map(|row| row.file_name.as_str())
        .collect::<BTreeSet<_>>();
    for entry in versions {
        if !entry.counted && origin == VersionsBlobOrigin::MssqlConfigTable {
            children_by_owner.remove(&entry.id);
            uncounted.insert(entry.id);
            continue;
        }
        // A configuration under vendor support stores each parent
        // configuration's full `.cf` as a row named by the configuration root
        // and the parent's uuid. The platform writes it out as
        // `Ext/ParentConfigurations/<name>.cf` and lists it nowhere in
        // `ConfigDumpInfo.xml` (8.5.1.1150 BSP 3.2.1.356: the versions blob
        // names `66193438-….81401d17-…`, the native file does not).
        let vendor = is_parent_configuration_body_id(&entry.id, &canonical_refs);
        // Validate storage membership above, but a detached object cannot
        // claim the canonical name of a live replacement in the checkpoint.
        if vendor || inventory.orphans.contains_row(&entry.id) {
            children_by_owner.remove(&entry.id);
            omitted.insert(entry.id);
            continue;
        }
        let name = match config_dump_top_name(
            &entry.id,
            &canonical_refs,
            inventory.module_text_paths,
            inventory.source_assets,
            inventory.emitted_source_asset_paths,
        ) {
            Ok(name) => name,
            // An unknown uncounted storage row already has a row diagnostic.
            // The completeness check below still requires every emitted row.
            Err(_) if !entry.counted && unknown_rows.contains(entry.id.as_str()) => {
                omitted.insert(entry.id);
                continue;
            }
            Err(error) => {
                unresolved_top_routes.push(format!("{}: {error}", entry.id));
                continue;
            }
        };
        if let Some(previous_id) = names.insert(name.clone(), entry.id.clone()) {
            bail!(
                "ConfigDumpInfo metadata name {name} is produced by both {previous_id} and {}",
                entry.id
            );
        }
        let children = children_by_owner
            .remove(&entry.id)
            .unwrap_or_default()
            .into_iter()
            .map(|(id, name)| ConfigDumpChildMetadata { name, id })
            .collect();
        let (id, mut config_version) = entry.into_export_pair(origin);
        if config_version.is_empty()
            && origin == VersionsBlobOrigin::CfStorageImage
            && source_version == InfobaseConfigSourceVersion::V2_22
        {
            let row = inventory
                .cf_rows
                .and_then(|rows| rows.get(id.as_str()))
                .with_context(|| format!("missing CF body for configVersion [id={id}]"))?;
            config_version = cf_blob_stamp(row)?;
        }
        metadata.push(ConfigDumpMetadata {
            name,
            id,
            config_version,
            children,
        });
    }
    if !unresolved_top_routes.is_empty() {
        if partial_inventory_policy == ConfigDumpInfoPartialInventoryPolicy::Skip {
            return Ok(None);
        }
        let unresolved = unresolved_top_routes
            .iter()
            .take(64)
            .cloned()
            .collect::<Vec<_>>();
        bail!(
            "ConfigDumpInfo has {} entries without canonical routes [{}]",
            unresolved_top_routes.len(),
            unresolved.join(", ")
        );
    }
    if !children_by_owner.is_empty() {
        let owners = children_by_owner
            .keys()
            .take(8)
            .cloned()
            .collect::<Vec<_>>();
        bail!(
            "ConfigDumpInfo child metadata has no versioned owner: {}",
            owners.join(", ")
        );
    }

    let warnings = check_emitted_inventory(
        inventory.emitted_rows.iter().filter_map(|row| {
            let id = row.file_name.as_str();
            let owner = id.split_once('.').map_or(id, |(owner, _)| owner);
            ((row.metadata_xml_path.is_some()
                || row.module_text_path.is_some()
                || row.source_asset_path.is_some())
                && is_uuid_like_ascii(owner.as_bytes())
                && !is_parent_configuration_body_id(id, &canonical_refs))
            .then_some(id)
        }),
        &metadata,
        &uncounted,
    )?;
    metadata.sort_by(|left, right| left.name.cmp(&right.name));
    let serialize_started = Instant::now();
    let xml = format_config_dump_info_xml(source_version, metadata)?;
    if profile_native_inventory() {
        eprintln!(
            "native inventory XML serialization: {} ms",
            elapsed_ms(serialize_started)
        );
    }
    let path = output_dir.join(CONFIG_DUMP_INFO_FILE_NAME);
    output
        .write(&path, xml)
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(Some(WrittenInventory { warnings, omitted }))
}

pub(super) fn uncounted_warning(id: &str) -> String {
    format!(
        "uncounted_config_version: omitted from ConfigDumpInfo.xml beyond the declared database versions count [id={id}]"
    )
}

fn check_emitted_inventory<'a>(
    emitted: impl Iterator<Item = &'a str>,
    metadata: &[ConfigDumpMetadata],
    uncounted: &BTreeSet<String>,
) -> Result<Vec<String>> {
    let mut missing = emitted.collect::<BTreeSet<_>>();
    for entry in metadata {
        missing.remove(entry.id.as_str());
    }
    let mut warnings = Vec::new();
    for id in missing {
        if !uncounted.contains(id) {
            bail!("missing_config_version: exported row has no ConfigDumpInfo.xml entry [id={id}]");
        }
        warnings.push(uncounted_warning(id));
    }
    Ok(warnings)
}

/// Raw stamps from `versions` or `configinfo`, including any CF pairs
/// beyond the declared count. These are storage identities, not XML stamps.
pub fn stored_config_versions(entries: &[(String, Vec<u8>)]) -> Option<BTreeMap<String, String>> {
    let (_, versions) = stored_entries(entries)?;
    Some(
        versions
            .into_iter()
            .map(|entry| (entry.id, entry.version))
            .collect(),
    )
}

/// An incremental CF render only patches existing configVersion attributes.
/// A row without an effective stamp needs a full render even if the raw UUID
/// in the archive matches the previous one.
#[doc(hidden)]
pub fn cf_update_versions(entries: &[(String, Vec<u8>)]) -> Option<BTreeMap<String, String>> {
    let (origin, versions) = stored_entries(entries)?;
    versions
        .into_iter()
        .map(|entry| {
            let (id, stamp) = entry.into_export_pair(origin);
            (!stamp.is_empty()).then_some((id, stamp))
        })
        .collect()
}

fn stored_entries(
    entries: &[(String, Vec<u8>)],
) -> Option<(VersionsBlobOrigin, Vec<ConfigVersionEntry>)> {
    let has = |name: &str| entries.iter().any(|(entry, _)| entry == name);
    let (name, origin) = if has("versions") {
        ("versions", VersionsBlobOrigin::CfStorageImage)
    } else if has("configinfo") && !has("root") {
        ("configinfo", VersionsBlobOrigin::ExtensionConfigInfo)
    } else {
        return None;
    };
    let (_, blob) = entries.iter().find(|(entry, _)| entry == name)?;
    let file_names = entries
        .iter()
        .map(|(entry, _)| entry.clone())
        .collect::<BTreeSet<_>>();
    let versions =
        without_unstored_nil_versions(parse_versions_blob(blob, origin).ok()?, &file_names);
    Some((origin, versions))
}

/// The same partition as write_config_dump_info_entries. Unlisted rows
/// still belong to the conversion batches, including whole tail objects.
#[derive(Default)]
pub(super) struct CurrentVersions {
    pub(super) listed: BTreeMap<String, String>,
    pub(super) tail: BTreeMap<String, String>,
    pub(super) vendors: BTreeMap<String, String>,
}

pub(super) fn current_config_versions(
    blob: &[u8],
    orphans: &OrphanDescriptors,
    file_names: &BTreeSet<String>,
    canonical_refs: &BTreeMap<String, String>,
) -> Result<CurrentVersions> {
    let mut current = CurrentVersions::default();
    let entries = export_versions(blob, VersionsBlobOrigin::MssqlConfigTable)?;
    for entry in without_unstored_nil_versions(entries, file_names) {
        let group = if is_parent_configuration_body_id(&entry.id, canonical_refs) {
            &mut current.vendors
        } else if !entry.counted || orphans.contains_row(&entry.id) {
            &mut current.tail
        } else {
            &mut current.listed
        };
        let (id, stamp) = entry.into_export_pair(VersionsBlobOrigin::MssqlConfigTable);
        group.insert(id, stamp);
    }
    Ok(current)
}

// Full export, inventory and incremental selection must see identical stamps.
// The projected classic row carries only UUIDs for saving a .cf.
fn export_versions(blob: &[u8], origin: VersionsBlobOrigin) -> Result<Vec<ConfigVersionEntry>> {
    if origin == VersionsBlobOrigin::MssqlConfigTable
        && let Some(rows) = offline_rows::active()
        && let Some(ids) = &rows.blob_versions
    {
        return Ok(ids
            .iter()
            .map(|(id, version)| ConfigVersionEntry {
                id: id.clone(),
                version: version.clone(),
                counted: true,
            })
            .collect());
    }
    parse_versions_blob(blob, origin)
}

fn parse_versions_blob(blob: &[u8], origin: VersionsBlobOrigin) -> Result<Vec<ConfigVersionEntry>> {
    let plain = inflate_raw_deflate(blob).context("failed to inflate Config versions row")?;
    let text = std::str::from_utf8(&plain).context("Config versions row is not valid UTF-8")?;
    let text = text.trim_start_matches('\u{feff}');
    if origin == VersionsBlobOrigin::ExtensionConfigInfo {
        return parse_extension_config_info(text);
    }
    Ok(parse_main_versions(text, false)?.1)
}

/// Generation and reference checks require unambiguous names, including
/// those in the native uncounted tail.
fn parse_main_versions(
    text: &str,
    require_complete: bool,
) -> Result<(Uuid, Vec<ConfigVersionEntry>)> {
    let fields = split_1c_braced_fields(text, 0)
        .ok_or_else(|| anyhow!("Config versions row is not a structured 1C list"))?;
    if fields.first().map(|field| field.trim()) != Some("1") {
        bail!("Config versions row has an unsupported root discriminator");
    }
    let count = fields
        .get(1)
        .and_then(|field| field.trim().parse::<usize>().ok())
        .ok_or_else(|| anyhow!("Config versions row has no valid pair count"))?;
    if fields.len() % 2 != 0 {
        bail!(
            "Config versions row has {} fields, not two header fields and name/version pairs",
            fields.len()
        );
    } else if count > (fields.len() - 2) / 2 {
        bail!(
            "Config versions row declares {count} pairs but contains {} fields",
            fields.len()
        );
    }
    if require_complete && count == 0 {
        bail!("Config versions row does not count its generation entry");
    }

    let mut named = BTreeMap::<String, (Uuid, bool)>::new();
    let mut folded_names = BTreeSet::new();
    let mut generation = None;
    for (pair_index, pair) in fields[2..].chunks_exact(2).enumerate() {
        let name = parse_1c_quoted_string(pair[0].trim())
            .ok_or_else(|| anyhow!("Config versions row contains an invalid entry name"))?;
        let version_text = pair[1].trim();
        let version = Uuid::parse_str(version_text)
            .with_context(|| format!("Config versions entry {name:?} has invalid UUID"))?;
        if name.is_empty() {
            if generation.is_some() {
                bail!("Config versions row contains duplicate generation entry");
            }
            if pair_index >= count {
                bail!("Config versions generation entry is outside the counted prefix");
            }
            generation = Some(version);
            continue;
        }
        if require_complete && !folded_names.insert(name.to_lowercase()) {
            bail!("Config versions row contains aliased entry {name}");
        }
        // Only the first `count` pairs (including the single `""` generation
        // entry, wherever it sits) are counted.
        if named
            .insert(name.clone(), (version, pair_index < count))
            .is_some()
        {
            bail!("Config versions row contains duplicate entry {name}");
        }
    }
    let generation = generation.context("Config versions row has no generation entry")?;

    Ok((
        generation,
        named
            .into_iter()
            .filter(|(name, _)| !VERSIONS_EMBEDDED_SERVICE_NAMES.contains(&name.as_str()))
            .map(|(id, (version, counted))| ConfigVersionEntry {
                id,
                version: config_version(version),
                counted,
            })
            .collect(),
    ))
}

/// `configinfo`: `{0,{216,0,{<compat>,0}}},{2,<root>,},{N,("entry",<sha1 base64>)xN}`.
fn parse_extension_config_info(text: &str) -> Result<Vec<ConfigVersionEntry>> {
    let mut start = 0;
    let mut lists = Vec::new();
    while let Some(open) = text[start..].find('{').map(|at| start + at) {
        let end = scan_1c_braced_value(text, open)
            .ok_or_else(|| anyhow!("configinfo holds an unbalanced list"))?;
        lists.push(&text[open..end]);
        start = end;
    }
    let [_, _, entries] = lists.as_slice() else {
        bail!("configinfo holds {} lists, not three", lists.len());
    };
    let fields = split_1c_braced_fields(entries, 0)
        .ok_or_else(|| anyhow!("configinfo entry list is not a structured 1C list"))?;
    let count = fields
        .first()
        .and_then(|field| field.trim().parse::<usize>().ok())
        .ok_or_else(|| anyhow!("configinfo entry list has no count"))?;
    if count > fields.len() || fields.len() != 1 + 2 * count {
        bail!(
            "configinfo declares {count} entries but holds {} fields",
            fields.len()
        );
    }
    let mut named = BTreeMap::new();
    for pair in fields[1..].chunks_exact(2) {
        let name = parse_1c_quoted_string(pair[0].trim())
            .ok_or_else(|| anyhow!("configinfo holds an invalid entry name"))?;
        let hash = ibcmd_1c_text::decode_base64_mime_lenient(pair[1].trim())
            .filter(|hash| hash.len() == 20)
            .ok_or_else(|| anyhow!("configinfo entry {name:?} has no SHA-1"))?;
        let version = hash
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        if named.insert(name.clone(), version).is_some() {
            bail!("configinfo lists {name} twice");
        }
    }
    Ok(named
        .into_iter()
        .map(|(id, version)| ConfigVersionEntry {
            id,
            version,
            counted: true,
        })
        .collect())
}

/// The stamp a dynamic update leaves on the entries it writes beside the live
/// ones: `<id>_dynupdate_<session uuid>`, optionally with the usual `.part`
/// suffix.
///
/// These entries are **not** newer versions of the entry whose id they carry.
/// In ERP «Управление холдингом» 3.2.12.6 the id `024d5d02-…` is the scheduled
/// job `ЗакрытиеМесяца` in the live set and a form record named `Форма` in the
/// stamped set -- a scheduled job does not become a form, so the two sets name
/// different object spaces rather than two states of one.
///
/// The platform answers for itself which set is the configuration: the
/// `versions` row, its own inventory, lists the live entries and never the
/// stamped ones. Comparing the manifest against it therefore has to compare
/// the live half, and a stamped entry is outside that comparison by
/// construction instead of missing from it. Nothing here decides whether such
/// an entry should ever be exported; it decides only that its presence is not
/// an inventory defect.
const DYNAMIC_UPDATE_STAMP: &str = "_dynupdate_";

pub(super) fn is_dynamic_update_entry(name: &str) -> bool {
    name.contains(DYNAMIC_UPDATE_STAMP)
}

/// `versions` without records of nothing stored: a nil version naming no
/// entry of the container (2.1.34.1.cf: `"deleted"`), which the platform's
/// dump does not name either.
fn without_unstored_nil_versions(
    versions: Vec<ConfigVersionEntry>,
    file_names: &BTreeSet<String>,
) -> Vec<ConfigVersionEntry> {
    inventory_entries(versions, file_names).0
}

/// Return the object entries and the first unstored object omitted.
/// A stored deletion marker belongs to the service rows, like the optional
/// marker in `manifest_names`. A real stamp still requires a physical row.
fn inventory_entries(
    mut versions: Vec<ConfigVersionEntry>,
    file_names: &BTreeSet<String>,
) -> (Vec<ConfigVersionEntry>, Option<String>) {
    let mut omitted = None;
    versions.retain(|entry| {
        if entry.id == OPTIONAL_SERVICE_NAME {
            return entry.version != NIL_CONFIG_VERSION && !file_names.contains(&entry.id);
        }
        if entry.version == NIL_CONFIG_VERSION && !file_names.contains(&entry.id) {
            omitted.get_or_insert_with(|| entry.id.clone());
            return false;
        }
        true
    });
    (versions, omitted)
}

/// The names the `versions` row accounts for: its own entries and the service
/// rows every image of its origin holds beside them.
fn listed_names(versions: &[ConfigVersionEntry], origin: VersionsBlobOrigin) -> BTreeSet<&str> {
    versions
        .iter()
        .map(|entry| entry.id.as_str())
        .chain(origin.service_names().iter().copied())
        .collect()
}

/// The stored rows the `versions` row is compared with: every name but the
/// stamped entries and the service records that take no part in it.
fn manifest_names<'a>(file_names: impl IntoIterator<Item = &'a str>) -> BTreeSet<&'a str> {
    file_names
        .into_iter()
        .filter(|name| {
            !is_dynamic_update_entry(name)
                && *name != OPTIONAL_SERVICE_NAME
                && *name != DYNAMIC_UPDATE_SERVICE_NAME
        })
        .collect()
}

/// The published rows the `versions` row of the same table does not list.
///
/// After an online update removed an object, the rows an earlier generation
/// wrote for it stay in the table; the platform's inventory no longer lists
/// them and its own export publishes nothing for them. This is the same
/// comparison [`validate_versions_inventory`] makes, its "missing versions"
/// half.
pub(super) fn unlisted_entries<'a>(
    versions_blob: &[u8],
    published: impl IntoIterator<Item = &'a str>,
) -> Result<BTreeSet<String>> {
    let origin = VersionsBlobOrigin::MssqlConfigTable;
    let versions = parse_versions_blob(versions_blob, origin)?;
    let listed = listed_names(&versions, origin);
    Ok(manifest_names(published)
        .difference(&listed)
        .map(|name| (*name).to_owned())
        .collect())
}

#[doc(hidden)]
pub fn validate_effective_inventory(blob: &[u8], names: &BTreeSet<String>) -> Result<()> {
    let origin = VersionsBlobOrigin::MssqlConfigTable;
    let versions = without_unstored_nil_versions(parse_versions_blob(blob, origin)?, names);
    validate_versions_inventory(&versions, names, origin)
}

fn complete_main_versions(blob: &[u8]) -> Result<(Uuid, Vec<ConfigVersionEntry>)> {
    let plain = ibcmd_restructure::configuration_service::inflate_complete_row(blob)
        .context("Config versions is not a complete stored row")?;
    ibcmd_restructure::brace::parse_row_strict(&plain).context("Config versions framing")?;
    let text = std::str::from_utf8(&plain)?.trim_start_matches('\u{feff}');
    parse_main_versions(text, true)
}

pub(super) fn read_effective_generation(blob: &[u8], names: &BTreeSet<String>) -> Result<Uuid> {
    let (generation, versions) = complete_main_versions(blob)?;
    let origin = VersionsBlobOrigin::MssqlConfigTable;
    let versions = without_unstored_nil_versions(versions, names);
    validate_versions_inventory(&versions, names, origin)?;
    Ok(generation)
}

/// Ordinary selected staging must not flatten dynamic or unfinished storage,
/// even when such service entries are omitted by the export inventory model.
#[doc(hidden)]
pub fn validate_ordinary_inventory(blob: &[u8], names: &BTreeSet<String>) -> Result<()> {
    super::config_save::refuse_unfinished_operation(names.iter().map(String::as_str))?;
    anyhow::ensure!(
        names
            .iter()
            .all(|name| !is_dynamic_update_entry(&name.to_ascii_lowercase())
                && !name.eq_ignore_ascii_case(DYNAMIC_UPDATE_SERVICE_NAME)),
        "selected import needs the complete ordinary Config inventory"
    );
    validate_effective_inventory(blob, names)
}

/// A standalone CF carries the complete archive inventory, including service
/// rows under the CF-specific manifest rules. Validate its own framing and
/// all entry identities before an atomic source export recognizes them.
/// The result says whether the inventory also proves absence.
#[doc(hidden)]
pub fn validate_cf_inventory(blob: &[u8], names: &BTreeSet<String>) -> Result<bool> {
    check_reference_inventory(
        Some(blob),
        names,
        VersionsBlobOrigin::CfStorageImage,
        InventoryRequirement::Exact,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InventoryRequirement {
    AllowExtraRows,
    Exact,
    // Even an unstored nil-stamped object can change which files sync removes.
    Incremental,
}

/// A missing row with a real stamp invalidates the snapshot. An unstored
/// nil-stamped object or an extra physical row prevents proving absence.
pub(super) fn check_reference_inventory(
    versions_blob: Option<&[u8]>,
    names: &BTreeSet<String>,
    origin: VersionsBlobOrigin,
    requirement: InventoryRequirement,
) -> Result<bool> {
    let require_exact = requirement != InventoryRequirement::AllowExtraRows;
    let Some(blob) = versions_blob else {
        if require_exact || names.contains(STAGE_INVENTORY_ROW) {
            bail!("full Config export has no versions row");
        }
        // Unversioned inputs can still supply names for positive lookups.
        return Ok(false);
    };
    let (_, versions) = complete_main_versions(blob)?;
    let (versions, omitted) = inventory_entries(versions, names);
    let exact = compare_versions_inventory(&versions, names, origin, require_exact)?;
    if requirement == InventoryRequirement::Incremental
        && let Some(id) = &omitted
    {
        bail!(
            "incremental export requires a verified Config inventory: missing nil-stamped row {id}. \
             Run a full export into an empty directory without --sync or --base"
        );
    }
    Ok(exact && omitted.is_none())
}

fn validate_versions_inventory(
    versions: &[ConfigVersionEntry],
    file_names: &BTreeSet<String>,
    origin: VersionsBlobOrigin,
) -> Result<()> {
    compare_versions_inventory(versions, file_names, origin, true)?;
    Ok(())
}

fn compare_versions_inventory(
    versions: &[ConfigVersionEntry],
    file_names: &BTreeSet<String>,
    origin: VersionsBlobOrigin,
    require_exact: bool,
) -> Result<bool> {
    let version_names = listed_names(versions, origin);
    let manifest_names = manifest_names(file_names.iter().map(String::as_str));
    if version_names == manifest_names {
        return Ok(true);
    }
    if !require_exact && version_names.is_subset(&manifest_names) {
        return Ok(false);
    }

    let missing = manifest_names
        .difference(&version_names)
        .take(8)
        .copied()
        .collect::<Vec<_>>();
    let unknown = version_names
        .difference(&manifest_names)
        .take(8)
        .copied()
        .collect::<Vec<_>>();
    bail!(
        "Config versions/manifest inventory mismatch: missing versions [{}], unknown versions [{}]",
        missing.join(", "),
        unknown.join(", ")
    )
}

fn add_configuration_group_references(
    canonical_refs: &mut BTreeMap<String, String>,
    metadata_texts: &[MetadataTextRow],
    configuration_module_groups: &BTreeSet<String>,
) -> Result<()> {
    if configuration_module_groups.is_empty() {
        return Ok(());
    }
    let configuration_names = metadata_texts
        .iter()
        .filter_map(|row| parse_configuration_reference_text_for_row(&row.text, &row.file_name))
        .collect::<BTreeSet<_>>();
    let mut names = configuration_names.into_iter();
    let name = names
        .next()
        .ok_or_else(|| anyhow!("configuration row-role group has no Configuration metadata"))?;
    if names.next().is_some() {
        bail!("configuration row-role group has multiple Configuration metadata owners");
    }
    let reference = format!("Configuration.{name}");
    for group in configuration_module_groups {
        canonical_refs.insert(group.clone(), reference.clone());
    }
    Ok(())
}

/// Finds the Configuration root's own canonical reference (`"Configuration.<Name>"`,
/// with no further `.` suffix) among `object_refs`.
///
/// The index is already built from the canonical root-envelope decoder by the
/// time this runs, so scanning it directly avoids re-decoding raw blob text
/// (which this function has no access to anyway).
pub(super) fn configuration_top_level_reference(
    object_refs: &BTreeMap<String, String>,
) -> Option<&str> {
    object_refs
        .values()
        .find(|reference| {
            reference
                .strip_prefix("Configuration.")
                .is_some_and(|suffix| !suffix.is_empty() && !suffix.contains('.'))
        })
        .map(String::as_str)
}

/// Registers `Configuration.<Name>.CommandInterface` /
/// `.MainSectionCommandInterface` for the Configuration record's own
/// embedded self-header identity, when that identity is a real uuid
/// distinct from the Configuration's storage key.
///
/// The Configuration object's own metadata text embeds a `{1,0,<uuid>}`
/// self-header. For an uncustomized configuration that uuid is the fixed
/// sentinel [`CONFIGURATION_COMMAND_INTERFACE_UUID`] (handled above), but
/// the platform allocates a real, per-configuration uuid there once the
/// Configuration-root command interface pair (`.9`/`.a`) has its own
/// storage records — confirmed against WMS5's `МодульWebОбмена_ERP25.cf`:
/// embedded self-header uuid `11a420f7-edda-47e2-bb56-c76b400a0bf6`,
/// carrying real `.9`/`.a` records that decode cleanly (to an all-empty
/// command interface, see [`CommandInterface::is_empty`]), and versioned
/// as their own top-level `versions` entries `11a420f7-....9` / `.a`.
/// Native `ConfigDumpInfo.xml` still names both
/// `Configuration.WebОбменERP25.MainSectionCommandInterface` /
/// `.CommandInterface` even though the export tree never materializes
/// their (empty) `Ext/*.xml` file — so the canonical name is derived here,
/// directly from the fixed suffix-to-role route, rather than depending on
/// a written/emitted source asset that may not exist for an empty record.
///
/// Harmless when the self-header identity never appears as its own
/// `versions` entry (confirmed for ERP УХ's `Web_Service`/`MDM_Management`,
/// whose analogous identity carries no `.9`/`.a` storage at all): the
/// alias is simply never looked up. Redundant-but-consistent when a full
/// application (confirmed for БСП demo, УТ) already resolves the same
/// entries through [`config_dump_top_name`]'s role-path fallback, since
/// both paths derive the identical route-based role name.
fn add_configuration_root_command_interface_references(
    canonical_refs: &mut BTreeMap<String, String>,
    configuration_groups: &BTreeSet<String>,
    object_refs: &BTreeMap<String, String>,
) {
    let Some(configuration_reference) = configuration_top_level_reference(object_refs) else {
        return;
    };
    for identity in configuration_groups {
        for suffix in ["9", "a"] {
            let Some(role) =
                ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
                    .route_by_suffix("Configuration", suffix)
                    .and_then(|route| Path::new(route.relative_path()).file_stem())
                    .and_then(|role| role.to_str())
            else {
                continue;
            };
            canonical_refs
                .entry(format!("{identity}.{suffix}"))
                .or_insert_with(|| format!("{configuration_reference}.{role}"));
        }
    }
}

fn is_parent_configuration_body_id(id: &str, canonical_refs: &BTreeMap<String, String>) -> bool {
    let Some((base, suffix)) = id.split_once('.') else {
        return false;
    };
    uuid::Uuid::parse_str(suffix).is_ok()
        && canonical_refs
            .get(base)
            .is_some_and(|reference| metadata_reference_family(reference) == Some("Configuration"))
}

/// Exact names of versioned rows, including body roles from current routing.
pub(super) fn current_versioned_names<'a>(
    inventory: &ConfigDumpInfoInventory<'_>,
    required_ids: impl Iterator<Item = &'a str>,
    canonical_refs: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>> {
    let mut names = canonical_refs.clone();
    // Only reference rows need comparison. In particular, an uncounted tail
    // omitted by native ConfigDumpInfo must not introduce a new routing demand.
    for id in required_ids {
        if is_parent_configuration_body_id(id, canonical_refs) {
            continue;
        }
        names.insert(
            id.to_owned(),
            config_dump_top_name(
                id,
                canonical_refs,
                inventory.module_text_paths,
                inventory.source_assets,
                inventory.emitted_source_asset_paths,
            )?,
        );
    }
    Ok(names)
}

pub(super) fn config_dump_top_name(
    id: &str,
    canonical_refs: &BTreeMap<String, String>,
    module_text_paths: &BTreeMap<String, PathBuf>,
    source_assets: &BTreeMap<String, SourceAsset>,
    emitted_source_asset_paths: &BTreeMap<String, PathBuf>,
) -> Result<String> {
    if let Some(reference) = canonical_refs.get(id) {
        return Ok(reference.clone());
    }
    let (base_id, _) = id
        .rsplit_once('.')
        .ok_or_else(|| anyhow!("ConfigDumpInfo entry {id} has no canonical metadata reference"))?;
    let base = canonical_refs
        .get(base_id)
        .ok_or_else(|| anyhow!("ConfigDumpInfo entry {id} has unknown metadata owner {base_id}"))?;
    // An asset this export actually discovered or emitted names its own role:
    // a form body writes `Ext/Form.xml`, which the platform names `.Form`
    // although the same row also yields the form module.
    let emitted_role_path = emitted_source_asset_paths
        .get(id)
        .or_else(|| source_assets.get(id).map(|asset| &asset.primary_path));
    if let Some(role_path) = emitted_role_path {
        let role = role_path
            .file_stem()
            .and_then(|role| role.to_str())
            .filter(|role| !role.is_empty())
            .ok_or_else(|| anyhow!("ConfigDumpInfo entry {id} has an invalid row-role route"))?;
        return Ok(format!("{base}.{role}"));
    }
    // Otherwise the typed (family, suffix) table decides, because it is read
    // off native record names and is exact for every row an owner family
    // stores: `Catalog` `.0`/`.1`/`.3` are `ObjectModule`/`Help`/`ManagerModule`
    // and `CommonModule` `.0` is `Module`. A record that decodes to nothing --
    // an empty help body or an empty command interface -- produces no file at
    // all, so only this table can name it.
    let (_, suffix) = id
        .rsplit_once('.')
        .ok_or_else(|| anyhow!("ConfigDumpInfo entry {id} has no row suffix"))?;
    let family = metadata_reference_family(base)
        .ok_or_else(|| anyhow!("ConfigDumpInfo entry {id} owner {base} names no family"))?;
    if let Some(role) = ibcmd_compiler_families::compiler::families::assets::SourceAssetRegistry
        .route_by_suffix(family, suffix)
        .and_then(|route| Path::new(route.relative_path()).file_stem())
        .and_then(|role| role.to_str())
    {
        return Ok(format!("{base}.{role}"));
    }
    // Only when the owner family declares no route for the suffix does the
    // module-text map get a say: it is derived from the owner's metadata text
    // rather than from the record itself.
    let role = module_text_paths
        .get(id)
        .and_then(|path| path.file_stem())
        .and_then(|role| role.to_str())
        .filter(|role| !role.is_empty())
        .ok_or_else(|| anyhow!("ConfigDumpInfo entry {id} has no typed row-role route"))?;
    Ok(format!("{base}.{role}"))
}

/// The metadata family a canonical reference names.
///
/// A reference is `Kind.Name` repeated (`Catalog.X`,
/// `Subsystem.A.Subsystem.B`, `DocumentJournal.J.Form.F`), and 1C forbids a
/// dot inside a metadata name, so the family is always the second-to-last
/// segment.
fn metadata_reference_family(reference: &str) -> Option<&str> {
    let segments = reference.split('.').collect::<Vec<_>>();
    if segments.len() < 2 || segments.len() % 2 != 0 {
        return None;
    }
    segments.get(segments.len() - 2).copied()
}

fn build_config_dump_children(
    metadata_texts: &[MetadataTextRow],
    object_refs: &BTreeMap<String, String>,
    canonical_refs: &BTreeMap<String, String>,
    version_ids: &BTreeSet<&str>,
    configuration_module_groups: &BTreeSet<String>,
    eds_export: Option<&super::eds_export::EdsExport<'_>>,
    partial_inventory_policy: ConfigDumpInfoPartialInventoryPolicy,
) -> Result<Option<BTreeMap<String, BTreeMap<String, String>>>> {
    let indexed_child_ids = object_refs
        .keys()
        .filter(|id| !version_ids.contains(id.as_str()))
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    let mut discovered_child_ids = BTreeSet::<String>::new();
    let mut children_by_owner = BTreeMap::<String, BTreeMap<String, String>>::new();
    let mut unresolved_child_roles = BTreeSet::<String>::new();

    for row in metadata_texts {
        let Some(owner_name) = canonical_refs.get(&row.file_name) else {
            continue;
        };
        if !version_ids.contains(row.file_name.as_str()) {
            continue;
        }
        // The Configuration record opens with its own metadata header, whose
        // uuid is the configuration's identity rather than a child of it: the
        // platform addresses the configuration by its storage key and its
        // parts by `<identity>.<n>`, and the bare identity never appears as a
        // `<Metadata>` id (0 occurrences across УТ, БСП demo, ERP УХ and both
        // ERP УХ mini-configurations).
        let configuration_identity = parse_configuration_header_uuid(&row.text);
        let dimension_builtin_fields = (row.kind.as_deref()
            == Some(ibcmd_schema::external_data_source_children::DIMENSION_TABLE_KIND))
        .then(|| {
            use ibcmd_metadata_model::metadata_model::external_data_source_children as eds;
            match eds_export.and_then(|index| index.prepared_tree(row)) {
                Some(tree) => eds::dimension_table_builtin_field_ids_from_row(tree),
                None => eds::dimension_table_builtin_field_ids(&row.text),
            }
            .ok()
        })
        .flatten();
        let local_service_children = owner_service_child_refs(row);
        for (header, offset) in
            nested_headers_with_offsets_from_text(&row.text, &row.file_name, |_| true)
        {
            if version_ids.contains(header.uuid.as_str()) {
                continue;
            }
            if configuration_identity.as_deref() == Some(header.uuid.as_str()) {
                continue;
            }
            if configuration_module_groups.contains(&header.uuid) {
                continue;
            }
            if header.uuid == CONFIGURATION_COMMAND_INTERFACE_UUID
                && !object_refs.contains_key(&header.uuid)
            {
                continue;
            }
            // Native ConfigDumpInfo omits built-in dimension table fields,
            // even though their layouts contain ordinary metadata headers.
            if dimension_builtin_fields
                .as_ref()
                .is_some_and(|fields| fields.contains(&header.uuid))
            {
                continue;
            }
            let child_name = if let Some(name) =
                eds_export.and_then(|eds| eds.reference_name(&header.uuid))
            {
                name.to_owned()
            } else if let Some(name) = local_service_children
                .as_ref()
                .and_then(|map| map.get(&header.uuid))
            {
                name.clone()
            } else if let Some(indexed) = object_refs.get(&header.uuid) {
                if indexed
                    .strip_prefix(owner_name)
                    .is_some_and(|suffix| suffix.starts_with('.'))
                {
                    indexed.clone()
                } else if let Some(local) =
                    row.kind
                        .as_deref()
                        .zip(row.header.as_ref())
                        .and_then(|(kind, owner)| {
                            let _brace_jumps = register_brace_jumps([row.text.as_str()]);
                            standalone_child_reference(
                                kind,
                                &owner.name,
                                &row.text,
                                offset,
                                &header,
                                &BTreeMap::new(),
                                &BTreeMap::new(),
                            )
                        })
                {
                    local
                } else {
                    bail!(
                        "ConfigDumpInfo child {} ({indexed}) has no known role under {} ({owner_name})",
                        header.uuid,
                        row.file_name
                    );
                }
            } else if row.kind.as_deref() == Some("DocumentJournal") {
                format!("{owner_name}.Column.{}", header.name)
            } else {
                unresolved_child_roles.insert(format!(
                    "{} {}: {} ({})",
                    row.kind.as_deref().unwrap_or("<unknown>"),
                    row.file_name,
                    header.uuid,
                    header.name
                ));
                continue;
            };
            if !child_name
                .strip_prefix(owner_name)
                .is_some_and(|suffix| suffix.starts_with('.'))
            {
                bail!(
                    "ConfigDumpInfo child {} ({child_name}) is not owned by {} ({owner_name})",
                    header.uuid,
                    row.file_name
                );
            }
            discovered_child_ids.insert(header.uuid.clone());
            let children = children_by_owner.entry(row.file_name.clone()).or_default();
            if children.insert(header.uuid.clone(), child_name).is_some() {
                bail!(
                    "ConfigDumpInfo child {} is repeated under {} ({owner_name})",
                    header.uuid,
                    row.file_name
                );
            }
        }
    }

    if !unresolved_child_roles.is_empty() {
        if partial_inventory_policy == ConfigDumpInfoPartialInventoryPolicy::Skip {
            return Ok(None);
        }
        let unresolved = unresolved_child_roles
            .iter()
            .take(64)
            .cloned()
            .collect::<Vec<_>>();
        bail!(
            "ConfigDumpInfo has {} children without canonical metadata roles [{}]",
            unresolved_child_roles.len(),
            unresolved.join(", ")
        );
    }

    let discovered = discovered_child_ids
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    if !indexed_child_ids.is_subset(&discovered) {
        if partial_inventory_policy == ConfigDumpInfoPartialInventoryPolicy::Skip {
            return Ok(None);
        }
        let missing = indexed_child_ids
            .difference(&discovered)
            .take(8)
            .copied()
            .collect::<Vec<_>>();
        bail!(
            "ConfigDumpInfo child inventory is missing indexed metadata [{}]",
            missing.join(", ")
        );
    }
    Ok(Some(children_by_owner))
}

pub(super) fn config_version(version: Uuid) -> String {
    let mut value = String::with_capacity(40);
    for byte in version.to_bytes_le() {
        value.push_str(&format!("{byte:02x}"));
    }
    value.push_str("00000000");
    value
}

#[expect(dead_code, reason = "moved verbatim in #559; cleanup later")]
pub(super) fn empty_config_dump_info(
    source_version: InfobaseConfigSourceVersion,
) -> Result<Vec<u8>> {
    format_config_dump_info_xml(source_version, Vec::new())
}

fn format_config_dump_info_xml(
    source_version: InfobaseConfigSourceVersion,
    metadata: Vec<ConfigDumpMetadata>,
) -> Result<Vec<u8>> {
    let version = match source_version {
        InfobaseConfigSourceVersion::V2_20 => NativeVersion::V2_20,
        InfobaseConfigSourceVersion::V2_21 => NativeVersion::V2_21,
        InfobaseConfigSourceVersion::V2_22 => NativeVersion::V2_22,
    };
    Ok(ConfigDumpInfo::native(version, metadata).to_native_bytes()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_children_take_their_native_roles_from_the_enclosing_collection() {
        use ibcmd_format_schema::queue;

        let owner = "10000000-0000-4000-8000-000000000001";
        let attribute = "10000000-0000-4000-8000-000000000002";
        let dimension = "10000000-0000-4000-8000-000000000003";
        let header = |id: &str, name: &str| {
            format!(
                r#"{{4,{{1,0,{id}}},"{name}",{{0}},"",0,0,00000000-0000-0000-0000-000000000000,0,0,3}}"#
            )
        };
        let collection = |class: &str, child: &str| {
            format!(r#"{{{class},1,{{{{0,{{2,{child},{{"Pattern",{{"S"}}}}}}}},0}}}}"#)
        };
        let inventory = |dimensions: String| {
            let attributes = collection(
                queue::ATTRIBUTES_COLLECTION_CLASS,
                &header(attribute, "Body"),
            );
            let rows = [MetadataTextRow {
                file_name: owner.to_owned(),
                text: format!("{{1,{{0}},2,{attributes},{dimensions}}}"),
                object_code: None,
                header: parse_metadata_header_from_text(&header(owner, "Orders"), owner),
                kind: Some(queue::KIND.to_owned()),
                folder: None,
            }];
            let refs = build_metadata_object_reference_index_from_texts(&rows);
            build_config_dump_children(
                &rows,
                &refs,
                &refs,
                &BTreeSet::from([owner]),
                &BTreeSet::new(),
                None,
                ConfigDumpInfoPartialInventoryPolicy::Fail,
            )
        };
        let channel = header(dimension, "Channel");
        let children = inventory(collection(queue::DIMENSIONS_COLLECTION_CLASS, &channel))
            .unwrap()
            .unwrap();
        assert_eq!(children[owner][attribute], "Queue.Orders.Attribute.Body");
        assert_eq!(children[owner][dimension], "Queue.Orders.Dimension.Channel");

        // A command-like wrapper in an unknown collection is still unproved.
        let error = inventory(format!(
            "{{10000000-0000-4000-8000-000000000004,1,{{9,{channel}}}}}"
        ))
        .unwrap_err();
        assert!(error.to_string().contains(dimension));
    }

    #[test]
    fn eds_dimension_inventory_reuses_only_the_current_tree_and_omits_builtin_fields() {
        const DIMENSION: &str = "79581bb0-b72d-43bb-b988-8f45c602139a";
        const FIELD: &str = "14f0fede-eb01-4d95-926e-81ae880d946d";
        let fixtures =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/eds-matrix");
        let rows = [
            ("35f0f3eb-6bc6-455e-8200-2a8c1664122b", "root.txt"),
            ("959bb0a7-39af-49f7-97cd-b9702bcf6cf0", "cube.txt"),
            ("87f7ae12-3120-4257-92a1-11beacd7b790", "table.txt"),
            (DIMENSION, "dimension.txt"),
        ]
        .map(|(id, file)| {
            let raw = std::fs::read(fixtures.join(file)).unwrap();
            let binary = ibcmd_module_blob::deflate_raw(&raw).unwrap();
            config_row_from_binary(BinaryConfigRow {
                file_name: id.to_owned(),
                part_no: 0,
                data_size: binary.len() as i64,
                binary,
            })
        });
        let (audit, inputs) = audit_for_model(&rows, true);
        let export = eds_export::build(&audit.rows, "2.20", &inputs).unwrap();
        let dimension = audit
            .rows
            .iter()
            .find(|r| r.file_name == DIMENSION)
            .unwrap();
        let tree = inputs[DIMENSION]
            .normalized_tree(&dimension.text)
            .unwrap()
            .unwrap();
        assert!(std::ptr::eq(
            export.prepared_tree(dimension).unwrap(),
            tree.as_ref()
        ));

        let mut changed = dimension.clone();
        changed.text = dimension.text.replace(
            "38445275-c44f-4653-85a0-c7488ac3c6bd",
            "11111111-1111-4111-8111-111111111111",
        );
        assert!(export.prepared_tree(&changed).is_none());
        let name = export.descriptor_name(DIMENSION).unwrap();
        let canonical = BTreeMap::from([(DIMENSION.to_owned(), name.to_owned())]);
        let fields = BTreeMap::from([(FIELD.to_owned(), format!("{name}.Field.Поле1"))]);
        for (row, index) in [
            (dimension, Some(&export)),
            (dimension, None),
            (&changed, Some(&export)),
        ] {
            let children = build_config_dump_children(
                std::slice::from_ref(row),
                &fields,
                &canonical,
                &BTreeSet::from([DIMENSION]),
                &BTreeSet::new(),
                index,
                ConfigDumpInfoPartialInventoryPolicy::Fail,
            )
            .unwrap()
            .unwrap();
            assert_eq!(children[DIMENSION], fields);
        }
    }

    #[test]
    fn ordinary_selected_inventory_rejects_dynamic_alias_before_decoding_payload() {
        let names = BTreeSet::from(["root".to_owned(), "body_DYNUPDATE_unclassified".to_owned()]);
        let error = validate_ordinary_inventory(b"not a compressed row", &names).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("complete ordinary Config inventory"),
            "{error:#}"
        );
    }

    #[test]
    fn inventory_attempts_commit_their_own_input_and_xml_pair() {
        let key = |tag| NativeInventoryInputs {
            format: InfobaseConfigSourceVersion::V2_21,
            headers: [tag; 32],
            metadata: [0; 32],
            versions: [0; 32],
            parent_files: BTreeSet::new(),
            parents: [0; 32],
        };
        let reuse = Arc::new(NativeInventoryReuse::default());
        let left = NativeInventoryAttempt::new(reuse.clone());
        let right = NativeInventoryAttempt::new(reuse);
        left.record(key(1));
        right.record(key(2));
        left.finish(b"left");
        let (input, bytes) = right.cached().unwrap();
        assert!(input == key(1));
        assert_eq!(bytes.as_slice(), b"left");
        right.finish(b"right");
        let (input, bytes) = left.cached().unwrap();
        assert!(input == key(2));
        assert_eq!(bytes.as_slice(), b"right");
    }

    #[test]
    fn shared_register_part_id_retains_each_native_owner() {
        let shared = "11111111-2222-4222-8222-111111111111";
        let first = "55555555-6666-4666-8666-555555555555";
        let second = "77777777-8888-4888-8888-777777777777";
        let native = ibcmd_xml::config_dump_info::ConfigDumpInfo::parse(
            format!(r#"<ConfigDumpInfo version="2.21"><ConfigVersions>
            <Metadata name="AccumulationRegister.OpenOrders" id="{first}" configVersion="v1">
              <Metadata name="AccumulationRegister.OpenOrders.Attribute.Order" id="{shared}"/>
            </Metadata>
            <Metadata name="AccumulationRegister.ClosedOrders" id="{second}" configVersion="v2">
              <Metadata name="AccumulationRegister.ClosedOrders.Attribute.OriginalOrder" id="{shared}"/>
            </Metadata>
            </ConfigVersions></ConfigDumpInfo>"#).as_bytes(),
        ).unwrap();
        let row = |id: &str, owner: &str, name: &str| MetadataTextRow {
            file_name: id.to_owned(),
            text: format!(
                "{{4,\n{{27,\n{{2,\n{{3,\n{{1,0,{shared}}},\"{name}\",{{0}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}}\n}}\n}}\n}}"
            ),
            object_code: None,
            header: Some(MetadataHeader {
                uuid: id.to_owned(),
                name: owner.to_owned(),
                synonyms: Vec::new(),
                comment: String::new(),
            }),
            kind: Some("AccumulationRegister".to_owned()),
            folder: None,
        };
        let rows = [
            row(first, "OpenOrders", "Order"),
            row(second, "ClosedOrders", "OriginalOrder"),
        ];
        let canonical = native
            .entries
            .iter()
            .map(|entry| (entry.id.clone(), entry.name.clone()))
            .collect();
        let refs = BTreeMap::from([(
            shared.to_owned(),
            "AccumulationRegister.ClosedOrders.Attribute.OriginalOrder".to_owned(),
        )]);
        let actual = build_config_dump_children(
            &rows,
            &refs,
            &canonical,
            &BTreeSet::from([first, second]),
            &BTreeSet::new(),
            None,
            ConfigDumpInfoPartialInventoryPolicy::Fail,
        )
        .unwrap()
        .unwrap();
        let expected = native
            .entries
            .into_iter()
            .map(|entry| {
                (
                    entry.id,
                    entry
                        .children
                        .into_iter()
                        .map(|part| (part.id, part.name))
                        .collect(),
                )
            })
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn nested_module_role_depends_on_the_external_source_child_kind() {
        for (owner, module) in [
            ("ExternalDataSource.Source.Table.Entries", "ObjectModule"),
            ("ExternalDataSource.Source.Cube.Balance", "RecordSetModule"),
            (
                "ExternalDataSource.Source.Cube.Balance.DimensionTable.Dates",
                "ObjectModule",
            ),
        ] {
            let refs = BTreeMap::from([("id".to_owned(), owner.to_owned())]);
            assert_eq!(
                config_dump_top_name(
                    "id.2",
                    &refs,
                    &BTreeMap::new(),
                    &BTreeMap::new(),
                    &BTreeMap::new()
                )
                .unwrap(),
                format!("{owner}.{module}"),
            );
        }
    }

    #[test]
    fn common_command_empty_help_has_typed_route_and_unknown_suffix_stays_closed() {
        let refs = BTreeMap::from([(
            "command".to_owned(),
            "CommonCommand.PublicFixture".to_owned(),
        )]);
        let modules = BTreeMap::new();
        let assets = BTreeMap::new();
        let emitted = BTreeMap::new();
        assert_eq!(
            config_dump_top_name("command.1", &refs, &modules, &assets, &emitted).unwrap(),
            "CommonCommand.PublicFixture.Help"
        );
        for id in ["command.5", "command.99", "missing.1"] {
            assert!(config_dump_top_name(id, &refs, &modules, &assets, &emitted).is_err());
        }
    }

    #[test]
    fn dynamic_update_service_marker_is_not_an_object_inventory_entry() {
        let versions = vec![ConfigVersionEntry {
            id: "object.0".to_owned(),
            version: config_version(Uuid::nil()),
            counted: true,
        }];
        let names = [
            "object.0",
            "root",
            "version",
            "versions",
            "DynamicallyUpdated",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
        validate_versions_inventory(&versions, &names, VersionsBlobOrigin::CfStorageImage).unwrap();
    }

    #[test]
    fn a_versions_record_of_nothing_stored_is_no_inventory_entry() {
        // 2.1.34.1.cf lists `"deleted"` under the nil version with no such
        // entry in the container, and the native dump names nothing of it;
        // the mismatch failed the whole export.
        let versions = vec![
            ConfigVersionEntry {
                id: "object.0".to_owned(),
                version: config_version(Uuid::from_u128(1)),
                counted: true,
            },
            ConfigVersionEntry {
                id: "deleted".to_owned(),
                version: config_version(Uuid::nil()),
                counted: true,
            },
        ];
        let names = ["object.0", "root", "version", "versions"]
            .into_iter()
            .map(str::to_owned)
            .collect::<BTreeSet<_>>();
        let kept = without_unstored_nil_versions(versions, &names);
        assert_eq!(kept.len(), 1);
        validate_versions_inventory(&kept, &names, VersionsBlobOrigin::CfStorageImage).unwrap();
    }

    const GENERATION: &str = "00000000-0000-0000-0000-000000000001";

    /// A `versions` row as the `Config` table holds it: the generation entry,
    /// the three service entries and one entry per name.
    fn versions_row(names: &[&str]) -> Vec<u8> {
        stamped_versions_row(names, GENERATION)
    }

    fn stamped_versions_row(names: &[&str], version: &str) -> Vec<u8> {
        use flate2::{Compression, write::DeflateEncoder};
        use std::io::Write;

        let mut text = format!("{{1,{},\"\",{GENERATION}", names.len() + 4);
        for name in ["root", "version", "versions"].iter().chain(names) {
            text.push_str(&format!(",\"{name}\",{version}"));
        }
        text.push('}');
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(text.as_bytes()).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn stored_deletion_marker_is_service_only_but_a_real_stamp_requires_a_row() {
        let mut names = ["root", "version", "versions"]
            .map(str::to_owned)
            .into_iter()
            .collect::<BTreeSet<_>>();
        let row = versions_row(&["deleted"]);
        assert!(validate_cf_inventory(&row, &names).is_err());
        names.insert("deleted".into());
        assert!(validate_cf_inventory(&row, &names).unwrap());
        let nil = Uuid::nil().to_string();
        let marker = stamped_versions_row(&["deleted"], &nil);
        assert!(validate_cf_inventory(&marker, &names).unwrap());
        let body = stamped_versions_row(&["deleted", "object.0"], &nil);
        assert!(!validate_cf_inventory(&body, &names).unwrap());
        let incremental = |names: &BTreeSet<String>| {
            check_reference_inventory(
                Some(&body),
                names,
                VersionsBlobOrigin::MssqlConfigTable,
                InventoryRequirement::Incremental,
            )
        };
        assert!(
            incremental(&names)
                .unwrap_err()
                .to_string()
                .contains("object.0")
        );
        names.insert("object.0".into());
        assert!(validate_cf_inventory(&body, &names).unwrap());
        assert!(incremental(&names).unwrap());
    }

    #[test]
    fn extra_rows_prevent_proof_even_when_the_manifest_is_optional() {
        let row = versions_row(&["kept"]);
        let names = ["root", "version", "versions", "kept", "extra.0"]
            .map(str::to_owned)
            .into_iter()
            .collect();
        let check = |required| {
            check_reference_inventory(
                Some(&row),
                &names,
                VersionsBlobOrigin::CfStorageImage,
                required,
            )
        };
        assert!(!check(InventoryRequirement::AllowExtraRows).unwrap());
        assert!(
            check(InventoryRequirement::Exact)
                .unwrap_err()
                .to_string()
                .contains("extra.0")
        );
    }

    #[test]
    fn the_names_the_versions_row_does_not_list_are_the_unlisted_ones() {
        let row = versions_row(&["kept", "kept.0"]);
        let published = [
            "kept",
            "kept.0",
            "removed",
            "removed.0",
            "root",
            "version",
            "versions",
            // Service records take no part in the comparison.
            "DynamicallyUpdated",
            "deleted",
        ];
        assert_eq!(
            unlisted_entries(&row, published).unwrap(),
            BTreeSet::from(["removed".to_owned(), "removed.0".to_owned()])
        );
        assert!(
            unlisted_entries(&row, ["kept", "kept.0"])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_row_that_is_not_a_versions_list_lists_nothing() {
        assert!(unlisted_entries(b"not a deflate stream", ["a"]).is_err());
    }

    /// A `versions` row as the platform's import stages it: the generation entry
    /// and one entry per name, no service pairs, and a declared count that is
    /// two less than the pairs it holds.
    fn staged_versions_row(names: &[&str]) -> Vec<u8> {
        use flate2::{Compression, write::DeflateEncoder};
        use std::io::Write;

        let version = "00000000-0000-0000-0000-000000000001";
        let mut text = format!("{{1,{},\"\",{version}", names.len() - 1);
        for name in names {
            text.push_str(&format!(",\"{name}\",{version}"));
        }
        text.push('}');
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(text.as_bytes()).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn an_emitted_row_missing_from_the_inventory_is_named() {
        let id = "11111111-1111-4111-8111-111111111111";
        let error = check_emitted_inventory([id].into_iter(), &[], &BTreeSet::new())
            .unwrap_err()
            .to_string();
        assert!(error.contains("missing_config_version") && error.contains(id));
    }

    #[test]
    fn a_config_row_the_platform_staged_is_read_by_its_pairs() {
        let row = staged_versions_row(&["kept", "kept.0", "other"]);
        let entries = parse_versions_blob(&row, VersionsBlobOrigin::MssqlConfigTable).unwrap();
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["kept", "kept.0", "other"]
        );
        // The row declares 2 pairs for 4: the generation entry and `kept` are
        // the ones the platform lists in ConfigDumpInfo.xml, and the two after
        // them belong to the configuration all the same.
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.counted)
                .collect::<Vec<_>>(),
            [true, false, false]
        );
        assert_eq!(
            entries
                .iter()
                .filter(|entry| entry.counted)
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            ["kept"]
        );
        let current = current_config_versions(
            &row,
            &OrphanDescriptors::default(),
            &BTreeSet::new(),
            &BTreeMap::new(),
        )
        .unwrap();
        assert_eq!(
            current
                .listed
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["kept"]
        );
        assert_eq!(
            current.tail.keys().map(String::as_str).collect::<Vec<_>>(),
            ["kept.0", "other"]
        );
        // Native CF archives exported by 8.3.27.2214 and 8.5.1.1529 can carry
        // the same uncounted tail (e.g. 48 for 49 in corpus-managed-forms and
        // 4228 for 4230 in 8.5.1.1529/combined).
        let cf_entries = parse_versions_blob(&row, VersionsBlobOrigin::CfStorageImage).unwrap();
        assert_eq!(
            cf_entries
                .iter()
                .map(|entry| (entry.id.as_str(), entry.counted))
                .collect::<Vec<_>>(),
            [("kept", true), ("kept.0", false), ("other", false)]
        );
        assert_eq!(
            unlisted_entries(&row, ["kept", "removed", "root", "versions"]).unwrap(),
            BTreeSet::from(["removed".to_owned()])
        );
    }

    #[test]
    fn a_row_that_states_its_count_exactly_is_listed_whole() {
        let row = versions_row(&["a", "a.0", "b"]);
        let entries = parse_versions_blob(&row, VersionsBlobOrigin::MssqlConfigTable).unwrap();
        assert!(entries.iter().all(|entry| entry.counted));
        assert_eq!(entries.len(), 3);
    }

    #[test]
    fn a_row_that_declares_more_pairs_than_it_holds_is_refused() {
        use flate2::{Compression, write::DeflateEncoder};
        use std::io::Write;

        let version = "00000000-0000-0000-0000-000000000001";
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder
            .write_all(format!("{{1,5,\"\",{version},\"a\",{version}}}").as_bytes())
            .unwrap();
        let row = encoder.finish().unwrap();
        assert!(parse_versions_blob(&row, VersionsBlobOrigin::MssqlConfigTable).is_err());
        assert!(parse_versions_blob(&row, VersionsBlobOrigin::CfStorageImage).is_err());
    }

    #[test]
    fn a_row_with_an_odd_number_of_fields_is_refused() {
        use flate2::{Compression, write::DeflateEncoder};
        use std::io::Write;

        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        let version = "00000000-0000-0000-0000-000000000001";
        encoder
            .write_all(format!("{{1,2,\"\",{version},\"a\"}}").as_bytes())
            .unwrap();
        let row = encoder.finish().unwrap();
        assert!(parse_versions_blob(&row, VersionsBlobOrigin::MssqlConfigTable).is_err());
    }
}

/// One editor operation's independently checkable native inventory.
#[derive(Default)]
#[doc(hidden)]
pub struct NativeInventoryReuse(Mutex<Option<VerifiedNativeInventory>>);

type VerifiedNativeInventory = (NativeInventoryInputs, Arc<Vec<u8>>);

/// Inputs collected by one invocation of the native inventory writer.
#[doc(hidden)]
pub struct NativeInventoryAttempt {
    reuse: Arc<NativeInventoryReuse>,
    pending: Mutex<Option<NativeInventoryInputs>>,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct NativeInventoryInputs {
    pub(super) format: InfobaseConfigSourceVersion,
    pub(super) headers: [u8; 32],
    pub(super) metadata: [u8; 32],
    pub(super) versions: [u8; 32],
    pub(super) parent_files: BTreeSet<String>,
    pub(super) parents: [u8; 32],
}

impl NativeInventoryAttempt {
    fn new(reuse: Arc<NativeInventoryReuse>) -> Self {
        Self {
            reuse,
            pending: Mutex::new(None),
        }
    }

    pub(super) fn cached(&self) -> Option<VerifiedNativeInventory> {
        self.reuse.0.lock().ok()?.clone()
    }

    pub(super) fn record(&self, inputs: NativeInventoryInputs) {
        if let Ok(mut pending) = self.pending.lock() {
            *pending = Some(inputs);
        }
    }

    fn finish(&self, bytes: &[u8]) {
        if let Ok(mut pending) = self.pending.lock()
            && let Some(inputs) = pending.take()
            && let Ok(mut cached) = self.reuse.0.lock()
        {
            *cached = Some((inputs, Arc::new(bytes.to_vec())));
        }
    }
}

pub(super) fn native_headers_digest(rows: &[ConfigRowHeader]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    for row in rows {
        digest.update(row.file_name.len().to_le_bytes());
        digest.update(row.file_name.as_bytes());
        digest.update(row.part_no.to_le_bytes());
        digest.update(row.data_size.to_le_bytes());
    }
    digest.finalize().into()
}

pub(super) fn native_rows_digest(rows: &[ConfigRow]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    for row in rows {
        digest.update(row.file_name.len().to_le_bytes());
        digest.update(row.file_name.as_bytes());
        digest.update(row.part_no.to_le_bytes());
        digest.update(row.data_size.to_le_bytes());
        digest.update(row.binary_hex.len().to_le_bytes());
        digest.update(row.binary_hex.as_bytes());
        #[cfg(not(test))]
        if let Some(bytes) = &row.binary {
            digest.update([1]);
            digest.update(bytes.len().to_le_bytes());
            digest.update(bytes);
        } else {
            digest.update([0]);
        }
    }
    digest.finalize().into()
}

pub(super) fn native_versions_digest(row: &BinaryConfigRow) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update(&row.binary);
    // A classic row alone cannot identify XML carrying full object IDs.
    if let Some(rows) = offline_rows::active()
        && rows.blob_versions.is_some()
        && let Some(tree) = &rows.object_generation
    {
        digest.update(tree.as_bytes());
    }
    digest.finalize().into()
}

pub(super) fn profile_native_inventory() -> bool {
    std::env::var("IBCMD_RS_PROFILE_NATIVE_INVENTORY")
        .ok()
        .and_then(|value| value.parse::<u8>().ok())
        == Some(1)
}

struct InventorySink {
    bytes: Mutex<Option<Vec<u8>>>,
    reuse: Option<NativeInventoryAttempt>,
}
impl FileSink for InventorySink {
    fn inventory_only(&self) -> bool {
        true
    }

    fn inventory_reuse(&self) -> Option<&NativeInventoryAttempt> {
        self.reuse.as_ref()
    }

    fn accept(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        if path
            .file_name()
            .is_some_and(|name| name == CONFIG_DUMP_INFO_FILE_NAME)
        {
            *self
                .bytes
                .lock()
                .map_err(|_| anyhow!("inventory sink poisoned"))? = Some(bytes.to_vec());
        }
        Ok(())
    }
}

/// Reads ConfigDumpInfo using the export's view and exact XML writer. No files
/// are written. `main_configuration` selects completed ConfigSave over Config;
/// this does not change the editor's custom byte-diff or raw Config APIs.
pub fn read_config_dump_info(args: &MssqlDumpConfigArgs) -> Result<Vec<u8>> {
    read_config_dump_info_with_sql(args, None, None)
}

#[doc(hidden)]
pub fn read_config_dump_info_with_sql(
    args: &MssqlDumpConfigArgs,
    sql: Option<crate::sql::SqlExec>,
    rows_snapshot: Option<Arc<BTreeMap<String, Arc<Vec<u8>>>>>,
) -> Result<Vec<u8>> {
    read_config_dump_info_reusing(args, sql, rows_snapshot, None)
}

#[doc(hidden)]
pub fn read_config_dump_info_reusing(
    args: &MssqlDumpConfigArgs,
    sql: Option<crate::sql::SqlExec>,
    rows_snapshot: Option<Arc<BTreeMap<String, Arc<Vec<u8>>>>>,
    reuse: Option<Arc<NativeInventoryReuse>>,
) -> Result<Vec<u8>> {
    if args.runtime_journal.is_some()
        || args.inflate
        || !args.file_names.is_empty()
        || !args.file_name_lists.is_empty()
        || !args.objects.is_empty()
        || args.include_config_save
        || args.base.is_some()
        || args.sync
        || !args.extract_metadata_xml
        || !args.extract_module_text
    {
        bail!(
            "ConfigDumpInfo requires an unfiltered read-only inventory without runtime_journal or inflate"
        );
    }
    let reuse = reuse
        .filter(|_| sql.is_some() && rows_snapshot.is_none())
        .map(NativeInventoryAttempt::new);
    let sink = Arc::new(InventorySink {
        bytes: Mutex::new(None),
        reuse,
    });
    let started = Instant::now();
    let report = dump_config_with(
        args,
        DumpHooks {
            sql,
            rows_snapshot,
            sink: Some(sink.clone()),
            object_recursion: None,
            select_objects: None,
            native_versions: false,
        },
    )?;
    if profile_native_inventory() {
        eprintln!(
            "native inventory in {} ms: {}",
            elapsed_ms(started),
            serde_json::to_string(&report.timings)?
        );
    }
    let bytes = sink
        .bytes
        .lock()
        .map_err(|_| anyhow!("inventory sink poisoned"))?
        .take();
    let bytes = bytes.ok_or_else(|| anyhow!("configuration inventory was not emitted"))?;
    if let Some(reuse) = &sink.reuse {
        reuse.finish(&bytes);
    }
    Ok(bytes)
}

#[cfg(test)]
mod versions_parsing_tests {
    use super::*;

    #[test]
    fn parse_main_versions_accepts_nonfirst_generation_entry_and_rejects_duplicates() {
        let generation_id = Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap();
        let a = Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap();
        let b = Uuid::parse_str("33333333-3333-4333-8333-333333333333").unwrap();
        let text = format!(r#"{{1,3,"obj-a",{a},"",{generation_id},"obj-b",{b}}}"#);
        let (parsed_gen, entries) = parse_main_versions(&text, true).unwrap();
        assert_eq!(parsed_gen, generation_id);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "obj-a");
        assert!(entries[0].counted);
        assert_eq!(entries[1].id, "obj-b");
        assert!(entries[1].counted);

        let duplicate =
            format!(r#"{{1,4,"obj-a",{a},"",{generation_id},"obj-b",{b},"",{generation_id}}}"#);
        assert!(parse_main_versions(&duplicate, true).is_err());

        let missing = format!(r#"{{1,2,"obj-a",{a},"obj-b",{b}}}"#);
        assert!(parse_main_versions(&missing, true).is_err());

        let uncounted_gen = format!(r#"{{1,1,"obj-a",{a},"",{generation_id},"obj-b",{b}}}"#);
        assert!(parse_main_versions(&uncounted_gen, false).is_err());
    }
}
