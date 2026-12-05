//! Research-only clean-room unsigned CFE builder and hash-only native census.
//! No database writes, native signatures, licensing records or platform calls.
#![forbid(unsafe_code)]

use anyhow::{Context, Result, ensure};
use ibcmd_cf::{
    archive::{CfArchive, decode_archive_uniform},
    bootstrap::{BootstrapCfProfile, publish_bootstrap_patch_new},
    payload::{PayloadEncoding, encode_payload},
};
use ibcmd_core::{
    artifact::StorageProfileId,
    limits::ResourceLimits,
    storage::{
        MultipartIdentity, StorageKey, StoragePatch, StoragePatchEntry, StoragePatchOutcome,
        StoragePatchTarget, StorageProvenance,
    },
};
use ibcmd_filedb::{Cell, FileDb};
use ibcmd_metadata_model::metadata_model::extension_create::{
    CreatedExtensionIdentities, create_default_extension_descriptors,
};
use ibcmd_mssql_extensions::{
    cas::{CasHash, CasManifest},
    mssql_extension_stage::{
        ConfigInfoIdentity, ExtensionStageRow, extension_namespace_prefix,
        generate_container_configinfo_manifest,
    },
    registry::decode_extension_zipped_info,
};
use ibcmd_schema::extension_registry::{ExtensionCreationProfile, ExtensionCreationPurpose};
use ibcmd_v8::format::Revision;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const LAB: &str = "F:/ibcmd-autonomy-817";
const MARKER: &str = "ibcmd-extension-lifecycle-oracle-v1";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>> {
    ensure!(
        text.len() % 2 == 0 && text.bytes().all(|c| c.is_ascii_hexdigit()),
        "invalid binary projection"
    );
    (0..text.len())
        .step_by(2)
        .map(|offset| Ok(u8::from_str_radix(&text[offset..offset + 2], 16)?))
        .collect()
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn hash_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut sha = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    Ok(format!("{:x}", sha.finalize()))
}

/// Every artifact/infobase path must be inside a newly owned F lab run.
fn owned_path(path: &Path) -> Result<PathBuf> {
    let lab = Path::new(LAB).canonicalize()?;
    let parent = path
        .parent()
        .context("missing artifact parent")?
        .canonicalize()?;
    let within = parent
        .strip_prefix(&lab)
        .context("artifact outside F lab")?;
    let name = within
        .components()
        .next()
        .context("artifact outside owned run")?
        .as_os_str()
        .to_string_lossy();
    let suffix = name
        .strip_prefix("extension-lifecycle-oracle-")
        .context("not a lifecycle oracle run")?;
    ensure!(
        suffix.len() == 32 && suffix.bytes().all(|c| c.is_ascii_hexdigit()),
        "invalid oracle run identity"
    );
    let run = lab.join(name.as_ref());
    ensure!(
        std::fs::read_to_string(run.join(".owned"))?.trim() == format!("{MARKER}:{suffix}"),
        "missing exact run custody marker"
    );
    let resolved = parent.join(path.file_name().context("missing artifact name")?);
    if resolved.exists() {
        ensure!(
            resolved.canonicalize()? == resolved,
            "artifact resolves elsewhere"
        );
    }
    Ok(resolved)
}

fn profile_id() -> Result<StorageProfileId> {
    Ok(StorageProfileId::parse(
        "storage:extension-lifecycle-oracle",
    )?)
}
fn packed(bytes: &[u8]) -> Result<Vec<u8>> {
    Ok(encode_payload(
        PayloadEncoding::RawDeflate,
        bytes,
        ResourceLimits::default(),
    )?)
}

fn inspect_unsigned_cfe(path: &Path) -> Result<Value> {
    let archive = decode_archive_uniform(
        File::open(path)?,
        ResourceLimits::default(),
        profile_id()?,
        StorageProvenance::new("clean-room extension creation oracle")?,
        PayloadEncoding::RawDeflate,
    )?;
    inspect_unsigned_archive(&archive, hash_file(path)?)
}

fn inspect_unsigned_archive(archive: &CfArchive, cfe_sha256: String) -> Result<Value> {
    let entries: BTreeMap<_, _> = archive
        .image()
        .entries()
        .iter()
        .map(|entry| (entry.logical_key().as_str(), entry.packed_payload()))
        .collect();
    let manifest =
        CasManifest::decode_bounded(entries.get("configinfo").context("missing configinfo")?)?;
    ensure!(
        manifest.identity().descriptor.is_empty(),
        "oracle accepts only explicitly unsigned authored artifacts"
    );
    ensure!(
        manifest.entries().len() + 1 == entries.len(),
        "unsigned graph contains extra records"
    );
    for entry in manifest.entries() {
        ensure!(
            CasHash::for_packed_bytes(
                entries
                    .get(entry.logical_name.as_str())
                    .context("missing authored child")?
            ) == entry.content_hash,
            "unsigned child digest mismatch"
        );
    }
    Ok(
        json!({"cfe_sha256":cfe_sha256,"format":format!("{:?}",archive.metadata().revision()),"storage_format":manifest.identity().storage_format,"descriptor_bytes":0,"configuration_id":manifest.identity().configuration_id.to_string(),"manifest_sha1":CasHash::for_packed_bytes(entries["configinfo"]).to_hex(),"children":manifest.entries().iter().map(|e|json!({"logical":e.logical_name,"sha1":e.content_hash.to_hex()})).collect::<Vec<_>>() }),
    )
}

fn unsigned_patch(build: &str, purpose: &str, name: &str) -> Result<StoragePatch> {
    let profile = ExtensionCreationProfile::from_build(build).context("unsupported exact build")?;
    let purpose = match purpose {
        "patch" => ExtensionCreationPurpose::Patch,
        "customization" => ExtensionCreationPurpose::Customization,
        "add-on" => ExtensionCreationPurpose::AddOn,
        _ => anyhow::bail!("unknown purpose"),
    };
    ensure!(
        name.starts_with("OracleUnsigned"),
        "not an oracle extension identity"
    );
    let ids = CreatedExtensionIdentities::fresh();
    let graph = create_default_extension_descriptors(profile, purpose, name, &ids)?;
    let mut rows = vec![
        ExtensionStageRow::new(
            graph.configuration_id.to_string(),
            packed(&graph.configuration)?,
        ),
        ExtensionStageRow::new(graph.role_id.to_string(), packed(&graph.role)?),
    ];
    // The existing standalone writer's unsigned form. Never extract, copy,
    // fabricate or transform a native identity/signature into this artifact.
    let identity = ConfigInfoIdentity {
        storage_format: match profile {
            ExtensionCreationProfile::V8327 => 80327,
            ExtensionCreationProfile::V851529 => 80501,
        },
        configuration_id: graph.configuration_id,
        descriptor: Vec::new(),
    };
    let manifest = generate_container_configinfo_manifest(&identity, &rows)?;
    rows.push(ExtensionStageRow::new("configinfo", packed(&manifest)?));
    rows.sort_unstable_by(|left, right| left.logical_name.cmp(&right.logical_name));
    let entries = rows
        .into_iter()
        .map(|row| -> Result<_> {
            let target = StoragePatchTarget::new(
                StorageKey::new(&row.logical_name)?,
                MultipartIdentity::single(),
                StorageProvenance::new("clean-room unsigned oracle")?,
            );
            Ok(StoragePatchEntry::new(
                target,
                StoragePatchOutcome::compiled(row.binary_data)?,
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(StoragePatch::new(entries)?)
}

fn generate(build: &str, purpose: &str, name: &str, output: &Path) -> Result<Value> {
    let patch = unsigned_patch(build, purpose, name)?;
    let header = BootstrapCfProfile::new(
        Revision::Format15,
        u32::try_from(patch.len())?,
        profile_id()?,
    )
    .with_extension();
    publish_bootstrap_patch_new(patch, header, output, ResourceLimits::default())?;
    inspect_unsigned_cfe(output)
}

#[derive(Deserialize)]
struct RegistryInput {
    table: String,
    name: String,
    id_hex: String,
    zipped_hex: String,
    row_sha256: String,
}
#[derive(Deserialize)]
struct CasInput {
    table: String,
    name: String,
    part_no: u32,
    data_size: u64,
    attributes: u32,
    packed_hex: String,
}
#[derive(Deserialize)]
struct GraphInput {
    registry: Vec<RegistryInput>,
    cas: Vec<CasInput>,
}

struct Group {
    packed: Vec<u8>,
    parts: Vec<Value>,
}

fn group_parts(rows: Vec<CasInput>) -> Result<BTreeMap<(String, String), Group>> {
    let mut groups = BTreeMap::<(String, String), Vec<CasInput>>::new();
    for row in rows {
        ensure!(
            matches!(row.table.as_str(), "active" | "stage"),
            "unknown CAS relation"
        );
        groups
            .entry((row.table.clone(), row.name.clone()))
            .or_default()
            .push(row);
    }
    let mut result = BTreeMap::new();
    for (key, mut rows) in groups {
        rows.sort_unstable_by_key(|row| row.part_no);
        let total = rows[0].data_size;
        let mut packed = Vec::new();
        let mut parts = Vec::new();
        for (index, row) in rows.into_iter().enumerate() {
            ensure!(
                row.part_no == u32::try_from(index)? && row.data_size == total,
                "incomplete physical CAS parts"
            );
            let bytes = unhex(&row.packed_hex)?;
            parts.push(json!({"part":row.part_no,"data_size":total,"attributes":row.attributes,"length":bytes.len(),"sha256":digest(&bytes)}));
            packed.extend(bytes);
        }
        ensure!(
            u64::try_from(packed.len())? == total,
            "CAS part lengths do not equal DataSize"
        );
        result.insert(key, Group { packed, parts });
    }
    Ok(result)
}

fn graph(input: GraphInput) -> Result<Value> {
    let groups = group_parts(input.cas)?;
    let mut owner_by_prefix = BTreeMap::<String, String>::new();
    let mut registry = Vec::new();
    let mut active_refs = BTreeMap::<String, BTreeSet<String>>::new();
    let mut stage_refs = BTreeMap::<String, BTreeSet<String>>::new();
    let mut complete = true;
    for row in input.registry {
        ensure!(
            matches!(row.table.as_str(), "active" | "ngs"),
            "unknown registry relation"
        );
        let id: [u8; 16] = unhex(&row.id_hex)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("invalid registry ID"))?;
        let prefix = extension_namespace_prefix(id);
        if let Some(previous) = owner_by_prefix.insert(prefix.clone(), row.name.clone()) {
            ensure!(previous == row.name, "registry stage prefix collision");
        }
        let decoded = decode_extension_zipped_info(&unhex(&row.zipped_hex)?);
        let mut record =
            json!({"table":row.table,"name":row.name,"prefix":prefix,"row_sha256":row.row_sha256});
        match decoded {
            Ok(info) => {
                record["active_root"] = json!(info.active_cas_root);
                record["active"] = json!(info.active);
                record["version"] = json!(info.version);
                if row.table == "active" && !info.active_cas_root.bytes().all(|c| c == b'0') {
                    let root = info.active_cas_root.to_ascii_lowercase();
                    active_refs
                        .entry(root.clone())
                        .or_default()
                        .insert(row.name.clone());
                    if let Some(body) = groups.get(&("active".into(), root.clone())) {
                        match CasManifest::decode_bounded(&body.packed) {
                            Ok(manifest) => {
                                record["manifest_descriptor_bytes"] =
                                    json!(manifest.identity().descriptor.len());
                                record["storage_format"] =
                                    json!(manifest.identity().storage_format);
                                record["children"]=json!(manifest.entries().iter().map(|entry| {
                                    let hash=entry.content_hash.to_hex();
                                    active_refs.entry(hash.clone()).or_default().insert(row.name.clone());
                                    let present=groups.contains_key(&("active".into(),hash.clone())); complete &= present;
                                    json!({"logical":entry.logical_name,"sha1":hash,"present":present})
                                }).collect::<Vec<_>>());
                            }
                            Err(_) => {
                                record["manifest_unclassified"] = json!(true);
                                complete = false;
                            }
                        }
                    } else {
                        record["missing_active_manifest"] = json!(true);
                        complete = false;
                    }
                }
            }
            Err(_) => {
                record["registry_unclassified"] = json!(true);
                complete = false;
            }
        }
        registry.push(record);
    }
    let mut cas = Vec::new();
    let mut stages = Vec::new();
    for ((table, name), group) in &groups {
        let hash = CasHash::for_packed_bytes(&group.packed).to_hex();
        let mut row = json!({"table":table,"name":name,"packed_sha1":hash,"packed_sha256":digest(&group.packed),"parts":group.parts});
        if table == "active" {
            let exact = name.eq_ignore_ascii_case(&hash);
            complete &= exact;
            row["name_matches_packed_sha1"] = json!(exact);
        } else if let Some((prefix, logical)) = name.split_once("__") {
            row["owner"] = json!(owner_by_prefix.get(prefix));
            if owner_by_prefix.get(prefix).is_none() {
                complete = false;
            }
            if !groups.contains_key(&("stage".into(), format!("{prefix}__configinfo"))) {
                complete = false;
                row["missing_stage_manifest"] = json!(true);
            }
            if logical == "configinfo" {
                let owner = owner_by_prefix
                    .get(prefix)
                    .cloned()
                    .unwrap_or_else(|| format!("unclassified:{prefix}"));
                stage_refs
                    .entry(hash.clone())
                    .or_default()
                    .insert(owner.clone());
                match CasManifest::decode_bounded(&group.packed) {
                    Ok(manifest) => {
                        let expected = manifest
                            .entries()
                            .iter()
                            .map(|e| format!("{prefix}__{}", e.logical_name))
                            .collect::<BTreeSet<_>>();
                        for (other_table, other_name) in groups.keys() {
                            if other_table == "stage"
                                && other_name.starts_with(&format!("{prefix}__"))
                                && other_name != name
                                && !expected.contains(other_name)
                            {
                                complete = false;
                            }
                        }
                        stages.push(json!({"owner":owner,"manifest_sha1":hash,"manifest_descriptor_bytes":manifest.identity().descriptor.len(),"children":manifest.entries().iter().map(|entry| {
                            let child=entry.content_hash.to_hex(); stage_refs.entry(child.clone()).or_default().insert(owner.clone());
                            let staged_name=format!("{prefix}__{}",entry.logical_name);
                            let present=if let Some(stored)=groups.get(&("stage".into(),staged_name)) { CasHash::for_packed_bytes(&stored.packed).to_hex()==child } else { groups.contains_key(&("active".into(),child.clone())) };
                            complete &= present;
                            json!({"logical":entry.logical_name,"sha1":child,"present":present})
                        }).collect::<Vec<_>>()}));
                    }
                    Err(_) => {
                        complete = false;
                        row["manifest_unclassified"] = json!(true);
                    }
                }
            }
        } else {
            complete = false;
            row["owner_unclassified"] = json!(true);
        }
        cas.push(row);
    }
    registry.sort_by_key(|row| {
        (
            row["table"].as_str().unwrap_or_default().to_owned(),
            row["name"].as_str().unwrap_or_default().to_owned(),
        )
    });
    let orphan_active: Vec<_> = groups
        .keys()
        .filter(|(table, name)| table == "active" && !active_refs.contains_key(name))
        .map(|(_, name)| name)
        .collect();
    Ok(
        json!({"classified":complete,"registry":registry,"cas":cas,"stages":stages,"active_references":active_refs,"staged_references":stage_refs,"unreferenced_active_rows":orphan_active}),
    )
}

fn file_snapshot(path: &Path) -> Result<Value> {
    let before = hash_file(path)?;
    let mut db = FileDb::open(path)?;
    let names = db
        .tables()
        .map(|table| table.name.clone())
        .collect::<Vec<_>>();
    let mut raw = File::open(path)?;
    let mut tables = BTreeMap::new();
    let mut registry = Vec::new();
    let mut cas = Vec::new();
    for name in names {
        let table = db.table(&name).context("table disappeared")?.clone();
        let rows = db.rows(&name)?;
        let mut fingerprints = rows
            .iter()
            .map(|row| digest(format!("{row:?}").as_bytes()))
            .collect::<Vec<_>>();
        fingerprints.sort_unstable();
        let mut header = None;
        if table.records_page > 0 {
            let mut bytes = [0u8; 24];
            raw.seek(SeekFrom::Start(
                u64::from(table.records_page) * u64::try_from(db.page_size())?,
            ))?;
            raw.read_exact(&mut bytes)?;
            header = Some(
                json!({"sha256":digest(&bytes),"counter":u32::from_le_bytes(bytes[4..8].try_into()?)}),
            );
        }
        tables.insert(name.clone(),json!({"rows":rows.len(),"row_hashes":fingerprints,"layout_sha256":digest(format!("{:?}",(&table.fields,&table.indexes)).as_bytes()),"record_header":header}));
        if name == "_EXTENSIONSINFO" || name == "_EXTENSIONSINFONGS" {
            let find = |field: &str| {
                table
                    .fields
                    .iter()
                    .position(|f| f.name == field)
                    .context("missing registry field")
            };
            let id = find("_IDRREF")?;
            let ext = find("_EXTNAME")?;
            let zipped = find("_EXTENSIONZIPPEDINFO")?;
            for row in rows {
                let (Cell::Binary(raw_id), Cell::String(extname), Cell::Binary(blob)) =
                    (&row[id], &row[ext], &row[zipped])
                else {
                    anyhow::bail!("unclassified registry row shape")
                };
                registry.push(RegistryInput {
                    table: if name == "_EXTENSIONSINFO" {
                        "active".into()
                    } else {
                        "ngs".into()
                    },
                    name: extname.clone(),
                    id_hex: hex(raw_id),
                    zipped_hex: hex(blob),
                    row_sha256: digest(format!("{row:?}").as_bytes()),
                });
            }
        } else if name == "CONFIGCAS" || name == "CONFIGCASSAVE" {
            for row in db.config_rows(&name)? {
                cas.push(CasInput {
                    table: if name == "CONFIGCAS" {
                        "active".into()
                    } else {
                        "stage".into()
                    },
                    name: row.file_name,
                    part_no: row.part_no,
                    data_size: row.data_size,
                    attributes: row.attributes,
                    packed_hex: hex(&row.binary),
                });
            }
        }
    }
    ensure!(
        hash_file(path)? == before,
        "File snapshot changed during read"
    );
    Ok(
        json!({"image_sha256":before,"locale":db.locale(),"tables":tables,"extension_graph":graph(GraphInput{registry,cas})?}),
    )
}

fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let result = match args.as_slice() {
        [command] if command == "identity" => {
            json!({"commit":option_env!("IBCMD_BUILD_COMMIT"),"dirty":option_env!("IBCMD_BUILD_DIRTY")})
        }
        [command, build, purpose, name, path] if command == "generate" => {
            generate(build, purpose, name, &owned_path(Path::new(path))?)?
        }
        [command, path] if command == "inspect-unsigned" => {
            inspect_unsigned_cfe(&owned_path(Path::new(path))?)?
        }
        [command, path] if command == "snapshot-file" => {
            let path = owned_path(Path::new(path))?;
            ensure!(
                path.file_name().and_then(|x| x.to_str()) == Some("1Cv8.1CD"),
                "not the exact owned File base"
            );
            file_snapshot(&path)?
        }
        [command] if command == "graph-json" => {
            graph(serde_json::from_reader(std::io::stdin().lock())?)?
        }
        _ => anyhow::bail!(
            "expected generate BUILD PURPOSE NAME CFE | inspect-unsigned CFE | snapshot-file 1Cv8.1CD | graph-json"
        ),
    };
    println!("{}", serde_json::to_string(&result)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_cf::bootstrap::{assemble_bootstrap_artifact, write_bootstrap_artifact};
    use std::io::Cursor;

    #[test]
    fn all_six_authored_unsigned_graphs_reopen_without_any_descriptor_material() {
        for (build, format) in [("8.3.27.2214", 80327), ("8.5.1.1529", 80501)] {
            for purpose in ["patch", "customization", "add-on"] {
                let patch = unsigned_patch(build, purpose, "OracleUnsignedGenerated").unwrap();
                let profile = BootstrapCfProfile::new(
                    Revision::Format15,
                    u32::try_from(patch.len()).unwrap(),
                    profile_id().unwrap(),
                )
                .with_extension();
                let artifact =
                    assemble_bootstrap_artifact(patch, profile, ResourceLimits::default()).unwrap();
                let mut bytes = Vec::new();
                write_bootstrap_artifact(&mut bytes, &artifact).unwrap();
                let archive = decode_archive_uniform(
                    Cursor::new(&bytes),
                    ResourceLimits::default(),
                    profile_id().unwrap(),
                    StorageProvenance::new("synthetic test").unwrap(),
                    PayloadEncoding::RawDeflate,
                )
                .unwrap();
                let receipt = inspect_unsigned_archive(&archive, digest(&bytes)).unwrap();
                assert_eq!(receipt["storage_format"], format);
                assert_eq!(receipt["descriptor_bytes"], 0);
                assert_eq!(receipt["children"].as_array().unwrap().len(), 2);
            }
        }
    }

    #[test]
    fn physical_parts_and_unowned_stage_are_not_silently_admitted() {
        let part = |table: &str, name: &str, part_no, data_size, bytes: &[u8]| CasInput {
            table: table.into(),
            name: name.into(),
            part_no,
            data_size,
            attributes: 0,
            packed_hex: hex(bytes),
        };
        assert!(group_parts(vec![part("active", "row", 0, 5, b"abc")]).is_err());
        assert!(group_parts(vec![part("active", "row", 1, 3, b"abc")]).is_err());
        let hash = CasHash::for_packed_bytes(b"synthetic").to_hex();
        let receipt = graph(GraphInput {
            registry: vec![],
            cas: vec![part("active", &hash, 0, 9, b"synthetic")],
        })
        .unwrap();
        assert_eq!(receipt["classified"], true);
        assert_eq!(receipt["unreferenced_active_rows"], json!([hash]));
        assert!(
            !serde_json::to_string(&receipt)
                .unwrap()
                .contains(&hex(b"synthetic"))
        );
        let receipt = graph(GraphInput {
            registry: vec![],
            cas: vec![part("stage", "unowned__row", 0, 3, b"abc")],
        })
        .unwrap();
        assert_eq!(receipt["classified"], false);
    }
}
