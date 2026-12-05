//! Registry-rooted extension images read through the publication descriptor.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result, ensure};
use ibcmd_filedb::{Cell, ConfigRow, Row, WriteSession};
use ibcmd_mssql_extensions::{
    cas::{CasGraphError, CasHash, CasManifest, validate_content_bytes, visit_file_cas},
    mssql_extension_stage::extension_namespace_prefix,
    registry::decode_file_extension_zipped_info,
};

use crate::{
    restructure::extensions::Adoption,
    snapshot::{StoredRow, StoredTimestamp, logical_stored_row},
};

fn logical(table: &str, rows: &[ConfigRow]) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut groups = BTreeMap::<String, Vec<StoredRow>>::new();
    for row in rows {
        ensure!(
            row.attributes == 0,
            "{table}: unsupported extension row attributes"
        );
        groups
            .entry(row.file_name.to_lowercase())
            .or_default()
            .push(StoredRow {
                name: row.file_name.clone(),
                part: row.part_no,
                creation: StoredTimestamp::File(row.creation.0),
                modified: StoredTimestamp::File(row.modified.0),
                attributes: row.attributes,
                data_size: row.data_size,
                bytes: row.binary.clone(),
            });
    }
    groups
        .into_values()
        .map(|group| {
            let first = group.first().context("empty extension row group")?;
            ensure!(
                group.iter().all(|r| r.name == first.name
                    && r.creation == first.creation
                    && r.modified == first.modified),
                "{table}: ambiguous extension part headers"
            );
            let bytes = logical_stored_row(table, &group, &first.name)?
                .context("extension row disappeared")?;
            Ok((first.name.clone(), bytes))
        })
        .collect()
}

struct Extension {
    name: String,
    prefix: String,
    root: CasHash,
}

fn registry(session: &WriteSession, rows: &[Row]) -> Result<Vec<Extension>> {
    let name = super::actual_name(session, "_EXTENSIONSINFO")?;
    let table = session
        .table(&name)
        .context("extension registry disappeared")?;
    let mut identities = BTreeSet::new();
    rows.iter()
        .map(|row| {
            let field = |name: &str| -> Result<&Cell> {
                let at = table
                    .fields
                    .iter()
                    .position(|f| f.name == name)
                    .with_context(|| format!("extension registry has no {name}"))?;
                row.get(at)
                    .context("extension registry record is truncated")
            };
            let Cell::Binary(id) = field("_IDRREF")? else {
                anyhow::bail!("extension registry has a nonbinary identity")
            };
            let id: [u8; 16] = id
                .as_slice()
                .try_into()
                .context("extension registry identity width")?;
            ensure!(
                id != [0; 16] && identities.insert(id),
                "empty or duplicate extension registry identity"
            );
            let Cell::String(name) = field("_EXTNAME")? else {
                anyhow::bail!("extension registry has a nonstring name")
            };
            ensure!(!name.is_empty(), "extension registry has an empty name");
            let Cell::Binary(info) = field("_EXTENSIONZIPPEDINFO")? else {
                anyhow::bail!("extension registry has nonbinary metadata")
            };
            ensure!(
                matches!(field("_USEDINDISTRIBUTEDINFOBASE")?, Cell::Bool(false)),
                "distributed extension state is not classified"
            );
            let Cell::String(master) = field("_MASTERNODE")? else {
                anyhow::bail!("extension master-node has a nonstring representation")
            };
            ensure!(
                ibcmd_mssql_extensions::registry::empty_file_master_node(master),
                "distributed extension master-node is not classified"
            );
            for column in ["_EXTENSIONORDER", "_EXTENSIONUSEPURPOSE", "_EXTENSIONSCOPE"] {
                let Cell::Number(value) = field(column)? else {
                    anyhow::bail!("extension registry {column} is not numeric")
                };
                let value = value
                    .parse::<u32>()
                    .with_context(|| format!("invalid extension registry {column}"))?;
                ensure!(
                    ibcmd_mssql_extensions::registry::file_registry_number(column, value),
                    "unsupported extension registry {column}"
                );
            }
            let decoded = decode_file_extension_zipped_info(info)
                .with_context(|| format!("extension {name:?} registry envelope"))?;
            // Preserve the former measured File adoption envelope admission.
            // The list/info reader recognizes both independent flag values
            // and named profiles; that is not a new main-apply contract.
            ensure!(
                decoded.unsafe_action_protection
                    && ibcmd_mssql_extensions::registry::has_empty_security_profile_marker(info),
                "extension {name:?} has an unmeasured adoption registry profile"
            );
            Ok(Extension {
                name: name.clone(),
                prefix: format!("{}__", extension_namespace_prefix(id)),
                root: CasHash::parse_hex(&decoded.active_cas_root)?,
            })
        })
        .collect()
}

fn check() -> std::result::Result<(), CasGraphError> {
    crate::cancel::check().map_err(|error| CasGraphError::Interrupted(error.to_string()))
}

fn image(
    root: CasHash,
    active: &BTreeMap<CasHash, Vec<u8>>,
    supplied: &BTreeMap<CasHash, Vec<u8>>,
) -> Result<Vec<ibcmd_restructure::descriptor::AdoptedObject>> {
    use ibcmd_restructure::descriptor::adoption::{
        adopted_object_from_plain, requires_descriptor_ast,
    };
    let mut out = Vec::new();
    visit_file_cas(
        root,
        |hash| {
            supplied
                .get(&hash)
                .or_else(|| active.get(&hash))
                .map(Vec::as_slice)
        },
        |name| requires_descriptor_ast(name).map_err(|e| CasGraphError::Visitor(e.to_string())),
        &mut check,
        |record| {
            check()?;
            if let Some(plain) = record.plain
                && let Some(object) =
                    adopted_object_from_plain(record.name, plain, record.configuration_root)
                        .map_err(|e| CasGraphError::Visitor(format!("{e:#}")))?
            {
                out.push(object);
            }
            check()?;
            Ok(())
        },
    )?;
    Ok(out)
}

pub(super) fn read(
    session: &WriteSession,
    registry_rows: &[Row],
    active_rows: &[ConfigRow],
    staged_rows: &[ConfigRow],
) -> Result<Vec<Adoption>> {
    let extensions = registry(session, registry_rows)?;
    let mut active = BTreeMap::new();
    for (name, packed) in logical("CONFIGCAS", active_rows)? {
        let hash = CasHash::parse_hex(&name)?;
        validate_content_bytes(hash, &packed, &mut check)?;
        ensure!(
            active.insert(hash, packed).is_none(),
            "duplicate active extension CAS identity"
        );
    }
    let mut staged = BTreeMap::<String, BTreeMap<String, Vec<u8>>>::new();
    for (name, packed) in logical("CONFIGCASSAVE", staged_rows)? {
        let extension = extensions
            .iter()
            .find(|e| name.starts_with(&e.prefix))
            .with_context(|| format!("orphan or unclassified extension stage {name:?}"))?;
        let logical = name
            .strip_prefix(&extension.prefix)
            .context("extension namespace disappeared")?;
        ensure!(!logical.is_empty(), "empty staged extension logical name");
        ensure!(
            staged
                .entry(extension.prefix.clone())
                .or_default()
                .insert(logical.to_owned(), packed)
                .is_none(),
            "duplicate staged extension row"
        );
    }
    let mut out = Vec::new();
    for extension in extensions {
        for object in image(extension.root, &active, &BTreeMap::new())
            .with_context(|| format!("active image of extension {:?}", extension.name))?
        {
            out.push(Adoption {
                extension: extension.name.clone(),
                image: "active",
                object,
            });
        }
        if let Some(rows) = staged.get(&extension.prefix) {
            let root = rows
                .get("configinfo")
                .context("staged extension has no configinfo")?;
            let manifest = CasManifest::decode_for_admission(root, &mut check)?;
            let expected = manifest
                .entries()
                .iter()
                .map(|e| (e.logical_name.as_str(), e.content_hash))
                .collect::<BTreeMap<_, _>>();
            let mut supplied = BTreeMap::new();
            for (name, bytes) in rows {
                let hash = CasHash::for_packed_bytes(bytes);
                ensure!(
                    name == "configinfo" || expected.get(name.as_str()) == Some(&hash),
                    "staged extension row is not classified by configinfo"
                );
                if let Some(old) = active.get(&hash) {
                    ensure!(old == bytes, "conflicting active/staged CAS content");
                }
                supplied.insert(hash, bytes.clone());
            }
            for object in image(CasHash::for_packed_bytes(root), &active, &supplied)
                .with_context(|| format!("staged image of extension {:?}", extension.name))?
            {
                out.push(Adoption {
                    extension: extension.name.clone(),
                    image: "staged",
                    object,
                });
            }
        }
    }
    Ok(out)
}
