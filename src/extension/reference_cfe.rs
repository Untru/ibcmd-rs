//! Verified reference `.cfe` container for preserving uncontrolled native
//! properties of adopted metadata objects during `cf bootstrap`.
//!
//! By 1C XML format design, an adopted object's XML file only records
//! properties that the extension explicitly controls/checks. When rebuilding a
//! `.cfe` from exported XML, uncontrolled native properties are absent from the
//! XML. When the original `.cfe` of the same extension is available, this
//! module validates extension ownership and decodes the original native
//! descriptors by UUID so uncontrolled properties can be preserved alongside
//! explicit XML overrides and child-object edits.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail, ensure};
use ibcmd_cf::archive::decode_packed_archive;
use ibcmd_core::{artifact::StorageProfileId, limits::ResourceLimits};
use ibcmd_dump_readers::extension::adoption::{self, NIL_UUID};
use ibcmd_metadata_model::metadata_model::{
    brace::parse_row,
    export::{
        ExportContext, NameIndex, export_descriptor, names, object_names, owned_object_names,
    },
    objects::parts::Compat,
    xml::{Element, MetadataXml},
};
use ibcmd_restructure::descriptor::{Slot, layout};
use ibcmd_restructure_engine::restructure::caches::slots::owner_record;
use sha1::{Digest, Sha1};
use uuid::Uuid;

use crate::{
    legacy_version::InfobaseConfigSourceVersion,
    module_blob::inflate_raw,
    mssql_dump::extension::{
        ResolvedIndexes, normalize_adopted_descriptor_text, normalize_reference_descriptor,
        validate_cfe_root_descriptor,
    },
    mssql_extension_stage::validate_container_configinfo_manifest,
};

const REFERENCE_CFE_PROFILE: &str = "storage:cfe-reference";

pub(super) struct ReferenceObject {
    pub element: Element,
    pub implicit_bases: BTreeMap<String, String>,
}

/// Verified read-only index of an original `.cfe` belonging to the extension
/// currently being built.
pub(crate) struct ReferenceCfe {
    configuration_id: Uuid,
    /// Verified packed payloads of entries listed in `configinfo` (lowercase key -> packed bytes).
    entries: BTreeMap<String, Vec<u8>>,
    /// Metadata objects reachable from the extension root (lowercase UUID -> kind).
    owned_objects: BTreeMap<String, &'static str>,
    export_context: ExportContext,
    /// Newer compatibility modes used as fallback when `--source-cfe` was
    /// compiled by a newer platform edition that promoted individual descriptor
    /// rows above `manifest.identity.storage_format` (e.g. a `Version8_3_17`
    /// extension whose `Catalog` row was promoted from record version 56 to 57
    /// by 8.3.27).
    promoted_export_contexts: Vec<ExportContext>,
}

impl ReferenceCfe {
    /// Loads and verifies `cfe_path` against `source_root/Configuration.xml`.
    pub(crate) fn load(
        cfe_path: &Path,
        source_root: &Path,
        version: InfobaseConfigSourceVersion,
        base: Option<&ResolvedIndexes>,
    ) -> Result<Self> {
        let canonical = fs::canonicalize(cfe_path)
            .with_context(|| format!("resolve --source-cfe `{}`", cfe_path.display()))?;
        ensure!(
            canonical.is_file(),
            "--source-cfe `{}` must be a .cfe file",
            cfe_path.display()
        );
        let file_len = fs::metadata(&canonical)
            .with_context(|| format!("read metadata for --source-cfe `{}`", cfe_path.display()))?
            .len();
        let limits = ResourceLimits::for_input_bytes(file_len);
        let file = File::open(&canonical)
            .with_context(|| format!("open --source-cfe `{}`", cfe_path.display()))?;
        let archive = decode_packed_archive(
            file,
            limits,
            StorageProfileId::parse(REFERENCE_CFE_PROFILE)
                .expect("static reference CFE profile id is valid"),
        )
        .map_err(|error| {
            anyhow!(
                "failed to decode --source-cfe `{}`: {error}",
                cfe_path.display()
            )
        })?;

        ensure!(
            super::is_extension(&archive),
            "--source-cfe `{}` must be a configuration extension (.cfe) archive",
            cfe_path.display()
        );

        let (_, _, raw_entries) = archive.into_parts();
        let mut packed_entries = BTreeMap::<String, Vec<u8>>::new();
        for entry in raw_entries {
            let (name, payload) = entry.into_parts();
            let key = name.to_ascii_lowercase();
            ensure!(
                packed_entries.insert(key.clone(), payload).is_none(),
                "--source-cfe contains duplicate entry `{name}`"
            );
        }
        ensure!(
            !packed_entries.contains_key("versions"),
            "--source-cfe `{}` must be an extension archive without `versions`",
            cfe_path.display()
        );

        let configinfo_packed = packed_entries
            .get("configinfo")
            .context("--source-cfe is missing `configinfo`")?;
        let configinfo_plain = inflate_raw(configinfo_packed)
            .context("failed to inflate --source-cfe `configinfo`")?;
        let manifest = validate_container_configinfo_manifest(&configinfo_plain)
            .context("--source-cfe `configinfo` manifest is invalid")?;

        // Verify every manifest entry exists in the archive with matching SHA-1
        // and no stray unmapped content rows exist.
        let mut mapped = BTreeSet::new();
        let mut entries = BTreeMap::new();
        for entry in &manifest.entries {
            let key = entry.logical_name.to_ascii_lowercase();
            let payload = packed_entries.get(&key).with_context(|| {
                format!(
                    "--source-cfe `configinfo` references missing entry `{}`",
                    entry.logical_name
                )
            })?;
            let actual_sha1: [u8; 20] = Sha1::digest(payload).into();
            ensure!(
                actual_sha1 == entry.packed_sha1,
                "--source-cfe entry `{}` SHA-1 does not match `configinfo`",
                entry.logical_name
            );
            mapped.insert(key.clone());
            entries.insert(key, payload.clone());
        }
        for key in packed_entries.keys() {
            if key != "configinfo" && !mapped.contains(key) {
                bail!("--source-cfe contains unmapped entry `{key}` absent from `configinfo`");
            }
        }

        // Verify that --source-cfe belongs to the exact same extension as source_root.
        let source_cfg_path = source_root.join("Configuration.xml");
        let source_cfg_bytes = fs::read(&source_cfg_path)
            .with_context(|| format!("read `{}`", source_cfg_path.display()))?;
        let source_cfg_doc = MetadataXml::parse(&source_cfg_bytes)?;
        let source_cfg_obj = source_cfg_doc.object()?;
        ensure!(
            source_cfg_obj.name == "Configuration"
                && source_cfg_obj
                    .path(&["Properties", "ConfigurationExtensionPurpose"])
                    .is_some(),
            "source package `{}` is not a configuration extension",
            source_root.display()
        );
        let source_cfg_uuid = source_cfg_obj
            .attr("uuid")
            .context("source Configuration.xml is missing uuid")?
            .parse::<Uuid>()
            .context("source Configuration.xml has invalid uuid")?;
        ensure!(
            manifest.identity.configuration_id == source_cfg_uuid,
            "--source-cfe belongs to a different extension (source CFE UUID {}, source XML UUID {})",
            manifest.identity.configuration_id,
            source_cfg_uuid
        );

        let configuration_id = manifest.identity.configuration_id;
        let root_key = configuration_id.hyphenated().to_string();
        let root_packed = entries
            .get(&root_key)
            .with_context(|| format!("--source-cfe is missing root descriptor `{root_key}`"))?;
        validate_cfe_root_descriptor(root_packed, &root_key)
            .with_context(|| format!("invalid --source-cfe root descriptor `{root_key}`"))?;
        let root_plain = inflate_raw(root_packed)
            .with_context(|| format!("failed to inflate --source-cfe root `{root_key}`"))?;
        let root_text = std::str::from_utf8(&root_plain)
            .with_context(|| format!("--source-cfe root `{root_key}` is not UTF-8"))?;
        let root_normalized = normalize_adopted_descriptor_text(root_text)
            .with_context(|| format!("failed to normalize --source-cfe root `{root_key}`"))?;
        let root_tree = parse_row(root_normalized.as_bytes())
            .with_context(|| format!("failed to parse --source-cfe root `{root_key}`"))?;

        let mut owned_objects = BTreeMap::<String, &'static str>::new();
        let mut name_index = NameIndex::default();
        name_index.insert_name(&root_key, "Configuration");

        // Top-level objects declared by the extension's Configuration root.
        let top_level = names::root_kinds(&root_tree);
        let mut pending: Vec<(String, Vec<(&'static str, String)>)> = Vec::new();
        for (raw_uuid, kind) in top_level {
            let uuid_lc = raw_uuid.to_ascii_lowercase();
            let Some(packed) = entries.get(&uuid_lc) else {
                continue;
            };
            owned_objects.insert(uuid_lc.clone(), kind);
            let Ok(plain) = inflate_raw(packed) else {
                continue;
            };
            let Ok(text) = std::str::from_utf8(&plain) else {
                continue;
            };
            let Ok(normalized) = normalize_adopted_descriptor_text(text) else {
                continue;
            };
            let Ok(tree) = parse_row(normalized.as_bytes()) else {
                continue;
            };
            if let Ok(obj_names) = object_names(kind, &tree) {
                name_index.add(&obj_names);
            } else if let Some((id, name)) = names::own_header(&tree) {
                name_index.insert_name(&id, &format!("{kind}.{name}"));
            }
            let children = names::owned_objects(&tree);
            if !children.is_empty() {
                pending.push((uuid_lc, children));
            }
        }

        // Owned child descriptors (Forms, Templates, nested Subsystems, Recalculations, ...).
        while let Some((owner_uuid, children)) = pending.pop() {
            let owner_name = name_index.name(&owner_uuid).map(str::to_owned);
            for (kind, child_uuid) in children {
                let child_lc = child_uuid.to_ascii_lowercase();
                if owned_objects.contains_key(&child_lc) {
                    continue;
                }
                let Some(packed) = entries.get(&child_lc) else {
                    continue;
                };
                owned_objects.insert(child_lc.clone(), kind);
                let Ok(plain) = inflate_raw(packed) else {
                    continue;
                };
                let Ok(text) = std::str::from_utf8(&plain) else {
                    continue;
                };
                let Ok(normalized) = normalize_adopted_descriptor_text(text) else {
                    continue;
                };
                let Ok(tree) = parse_row(normalized.as_bytes()) else {
                    continue;
                };
                if let Some(owner_name) = owner_name.as_deref() {
                    if let Ok(obj_names) = owned_object_names(kind, &tree, owner_name) {
                        name_index.add(&obj_names);
                    } else if let Some((id, name)) = names::own_header(&tree) {
                        name_index.add_named_child(format!("{owner_name}.{kind}.{name}"), id);
                    }
                }
                let nested = names::owned_objects(&tree);
                if !nested.is_empty() {
                    pending.push((child_lc, nested));
                }
            }
        }

        name_index.set_raw_unresolved_refs(true);
        if let Some(base) = base {
            for (id, name) in &base.object_refs {
                if !name.starts_with("Configuration.") && name != "Configuration" {
                    name_index.insert_name(id, name);
                }
                name_index.insert_base_known_id(id);
                name_index.insert_base_design_time_owner(id, name);
            }
            for (type_id, name) in &base.type_index {
                let local = name.strip_prefix("cfg:").unwrap_or(name);
                name_index.insert_type(type_id, local);
                name_index.insert_base_known_id(type_id);
            }
        }

        // The XML describes the destination. Decode the inherited properties
        // using the source archive's validated format, even when retargeting,
        // and allow known newer record formats promoted by a newer platform
        // edition that compiled `--source-cfe` (mirroring
        // `apply_check::plan::Decoder::decode_stored`).
        let storage_format = manifest.identity.storage_format;
        let compat = Compat(
            storage_format / 10_000,
            (storage_format / 100) % 100,
            storage_format % 100,
        );
        let promoted_export_contexts = [Compat(8, 3, 25), Compat(8, 3, 27), Compat(8, 5, 1)]
            .into_iter()
            .filter(|&promoted| promoted > compat)
            .map(|promoted| ExportContext {
                names: name_index.clone(),
                version: version.as_str().to_owned(),
                compat: promoted,
            })
            .collect();
        let export_context = ExportContext {
            names: name_index,
            version: version.as_str().to_owned(),
            compat,
        };

        Ok(Self {
            configuration_id,
            entries,
            owned_objects,
            export_context,
            promoted_export_contexts,
        })
    }

    /// Looks up an object by UUID in this verified extension CFE, checks that
    /// it belongs to the extension with matching kind and adoption identity,
    /// and decodes its full native metadata element (including uncontrolled
    /// properties omitted from 1C extension XML).
    pub(super) fn decode_adopted_object(
        &self,
        kind: &str,
        uuid: &str,
        xml_adopted: bool,
        xml_extended_uuid: Option<&str>,
    ) -> Result<Option<ReferenceObject>> {
        let uuid_lc = uuid.to_ascii_lowercase();
        let Some(&ref_kind) = self.owned_objects.get(&uuid_lc) else {
            return Ok(None);
        };
        ensure!(
            ref_kind == kind,
            "--source-cfe object {uuid_lc} belongs to extension {} as {ref_kind}, expected {kind}",
            self.configuration_id
        );
        let packed = self.entries.get(&uuid_lc).with_context(|| {
            format!("--source-cfe is missing payload for extension object {kind} ({uuid_lc})")
        })?;
        let plain = inflate_raw(packed).with_context(|| {
            format!("failed to inflate --source-cfe descriptor {kind} ({uuid_lc})")
        })?;
        let plain_text = std::str::from_utf8(&plain)
            .with_context(|| format!("--source-cfe descriptor {kind} ({uuid_lc}) is not UTF-8"))?;

        if xml_adopted {
            let header = adoption::header_of(plain_text, &uuid_lc).with_context(|| {
                format!("--source-cfe descriptor {kind} ({uuid_lc}) has no adoption header")
            })?;
            let parsed_adoption = adoption::parse(header).with_context(|| {
                format!("--source-cfe descriptor {kind} ({uuid_lc}) has invalid adoption header")
            })?;
            ensure!(
                parsed_adoption.adopted,
                "--source-cfe object {kind} ({uuid_lc}) is not marked Adopted"
            );
            if let Some(xml_ext) = xml_extended_uuid.map(str::trim).filter(|s| !s.is_empty())
                && !xml_ext.eq_ignore_ascii_case(NIL_UUID)
                && !parsed_adoption
                    .extended_object
                    .eq_ignore_ascii_case(NIL_UUID)
            {
                ensure!(
                    parsed_adoption
                        .extended_object
                        .eq_ignore_ascii_case(xml_ext),
                    "--source-cfe adopted {kind} ({uuid_lc}) extends {}, but source XML extends {xml_ext}",
                    parsed_adoption.extended_object
                );
            }
        }

        let (normalized, implicit_bases) = normalize_reference_descriptor(plain_text)
            .with_context(|| {
                format!("failed to normalize --source-cfe descriptor {kind} ({uuid_lc})")
            })?;
        let tree = parse_row(normalized.as_bytes()).with_context(|| {
            format!("failed to parse --source-cfe descriptor {kind} ({uuid_lc})")
        })?;
        let (header_uuid, _) = names::own_header(&tree).with_context(|| {
            format!("--source-cfe descriptor {kind} ({uuid_lc}) is missing header")
        })?;
        ensure!(
            header_uuid.eq_ignore_ascii_case(&uuid_lc),
            "--source-cfe descriptor {kind} ({uuid_lc}) header UUID mismatch: {header_uuid}"
        );

        if kind == ibcmd_schema::metadata_kind::CATALOG_KIND {
            let (owner, tag) = owner_record(&tree)?;
            ensure!(
                ibcmd_format_schema::catalog::is_known_owner_revision(
                    &tag.to_string(),
                    owner.len()
                ),
                "--source-cfe {kind} ({uuid_lc}): unsupported record version {tag} with {} slots",
                owner.len()
            );
            // A newer writer can promote a catalog in an older archive. The
            // reverse would mix a legacy row with a modern source manifest.
            let Some(Slot::Tag(legacy, modern, _)) = layout(kind).and_then(|l| l.slots.first())
            else {
                bail!("missing {kind} record version layout");
            };
            ensure!(
                tag != *legacy
                    || self.export_context.compat.for_descriptor(kind) < Compat(8, 3, 27),
                "--source-cfe {kind} ({uuid_lc}): record version {tag}, the compatibility mode stores {modern}"
            );
        }

        let xml = self
            .export_reference_descriptor(kind, normalized.as_bytes())
            .with_context(|| {
                format!("failed to decode --source-cfe descriptor {kind} ({uuid_lc})")
            })?;
        let document = MetadataXml::parse(xml.as_bytes()).with_context(|| {
            format!("failed to parse decoded --source-cfe descriptor {kind} ({uuid_lc})")
        })?;
        Ok(Some(ReferenceObject {
            element: document.object()?.clone(),
            implicit_bases,
        }))
    }

    fn export_reference_descriptor(&self, kind: &str, normalized: &[u8]) -> Result<String> {
        let first = export_descriptor(kind, normalized, &self.export_context);
        if first.is_ok() {
            return first;
        }
        for promoted in &self.promoted_export_contexts {
            if let Ok(xml) = export_descriptor(kind, normalized, promoted) {
                return Ok(xml);
            }
        }
        first
    }
}
