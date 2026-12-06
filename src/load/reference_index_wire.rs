//! Private deterministic reference projection for an isolated CFE compiler.

use super::{LoadError, LoadReport, cfe_worker, source_policy_check};
use crate::{
    legacy_version::InfobaseConfigSourceVersion,
    mssql_dump::extension::ResolvedIndexes,
    source_oracle::{FileIdentity, file_identity, open_parent_guard},
};
use anyhow::{Context, Result, ensure};
use ibcmd_core::storage::Sha256Digest;
use ibcmd_form_body::MetadataTableStandardAttributes;
use ibcmd_restructure::brace::{Brace, parse_row_strict, serialize_row};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
};

const VERSION: u32 = 1;

/// Ordered pairs, rather than JSON maps that silently replace repeated keys.
/// A projection is lookup-only; source bytes and DB state are never part of it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    version: u32,
    type_index: Vec<(String, String)>,
    object_refs: Vec<(String, String)>,
    catalog_fields: Vec<(String, CatalogFields)>,
    constant_type_patterns: Vec<(String, String)>,
    compatibility_mode: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogFields {
    code_length: Option<u32>,
    description_length: Option<u32>,
    owned: Option<bool>,
    hierarchical: Option<bool>,
    folder_hierarchy: Option<bool>,
    periodical: Option<bool>,
}

impl From<&MetadataTableStandardAttributes> for CatalogFields {
    fn from(value: &MetadataTableStandardAttributes) -> Self {
        Self {
            code_length: value.code_length,
            description_length: value.description_length,
            owned: value.owned,
            hierarchical: value.hierarchical,
            folder_hierarchy: value.folder_hierarchy,
            periodical: value.periodical,
        }
    }
}
impl From<CatalogFields> for MetadataTableStandardAttributes {
    fn from(value: CatalogFields) -> Self {
        Self {
            code_length: value.code_length,
            description_length: value.description_length,
            owned: value.owned,
            hierarchical: value.hierarchical,
            folder_hierarchy: value.folder_hierarchy,
            periodical: value.periodical,
        }
    }
}

fn digest(bytes: &[u8]) -> Result<String> {
    let mut hash = Sha256::new();
    for chunk in bytes.chunks(65536) {
        source_policy_check()?;
        hash.update(chunk);
    }
    source_policy_check()?;
    Ok(format!("{:x}", hash.finalize()))
}

fn pairs<T, U>(
    map: &BTreeMap<String, T>,
    mut project: impl FnMut(&T) -> Result<U>,
) -> Result<Vec<(String, U)>> {
    let mut out = Vec::new();
    out.try_reserve_exact(map.len()).map_err(|error| {
        ibcmd_core::storage::StorageBuildError::AllocationFailed {
            resource: "reference-index wire entries",
            reason: error.to_string(),
        }
    })?;
    for (name, value) in map {
        source_policy_check()?;
        out.push((name.clone(), project(value)?));
    }
    Ok(out)
}

fn canonical_pattern(pattern: &Brace) -> Result<String> {
    let bytes = serialize_row(pattern);
    ensure!(
        parse_row_strict(&bytes)? == *pattern,
        "reference-index constant type pattern does not roundtrip"
    );
    Ok(String::from_utf8(bytes)?)
}

/// Deterministic parent-side immutable projection and exact wire SHA-256.
pub(crate) fn encode(indexes: &ResolvedIndexes) -> Result<(Vec<u8>, String)> {
    ensure!(
        indexes.form_sources.is_empty() && indexes.main_source_root.is_none(),
        "reference-index context must be lookup-only, not a filesystem source context"
    );
    let wire = Wire {
        version: VERSION,
        type_index: pairs(&indexes.type_index, |value| Ok(value.clone()))?,
        object_refs: pairs(&indexes.object_refs, |value| Ok(value.clone()))?,
        catalog_fields: pairs(&indexes.catalog_fields, |value| Ok(value.into()))?,
        constant_type_patterns: pairs(&indexes.constant_type_patterns, canonical_pattern)?,
        compatibility_mode: indexes.compatibility_mode.clone(),
    };
    let bytes = serde_json::to_vec(&wire)?;
    let hash = digest(&bytes)?;
    Ok((bytes, hash))
}

fn unpack_pairs<T, U>(
    pairs: Vec<(String, T)>,
    mut project: impl FnMut(T) -> Result<U>,
) -> Result<BTreeMap<String, U>> {
    ensure!(
        pairs.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "reference-index wire keys must be unique and sorted"
    );
    let mut out = BTreeMap::new();
    for (name, value) in pairs {
        source_policy_check()?;
        out.insert(name, project(value)?);
    }
    Ok(out)
}

fn decode(bytes: &[u8], expected_sha256: &str) -> Result<ResolvedIndexes> {
    Sha256Digest::parse(expected_sha256)?;
    ensure!(
        digest(bytes)? == expected_sha256,
        "reference-index context SHA-256 differs"
    );
    let wire: Wire = serde_json::from_slice(bytes).context("reference-index context schema")?;
    ensure!(
        wire.version == VERSION,
        "unsupported reference-index context version {}",
        wire.version
    );
    let indexes = ResolvedIndexes {
        type_index: unpack_pairs(wire.type_index, Ok)?,
        object_refs: unpack_pairs(wire.object_refs, Ok)?,
        catalog_fields: unpack_pairs(wire.catalog_fields, |value| Ok(value.into()))?,
        constant_type_patterns: unpack_pairs(wire.constant_type_patterns, |text| {
            let parsed = parse_row_strict(text.as_bytes())
                .context("reference-index constant type pattern")?;
            ensure!(
                serialize_row(&parsed) == text.as_bytes(),
                "noncanonical reference-index constant type pattern"
            );
            Ok(parsed)
        })?,
        compatibility_mode: wire.compatibility_mode,
        ..ResolvedIndexes::default()
    };
    // This also rejects a missing optional field, alternate spelling/order,
    // trailing whitespace or a representation lost by a manual field codec.
    ensure!(
        encode(&indexes)?.0 == bytes,
        "noncanonical reference-index context"
    );
    Ok(indexes)
}

struct ContextFile {
    requested: PathBuf,
    canonical_parent: PathBuf,
    parent_identity: FileIdentity,
    _parent_guard: File,
    path: PathBuf,
    stamp: cfe_worker::FileStamp,
    indexes: ResolvedIndexes,
}

impl ContextFile {
    fn open(path: &Path, expected_sha256: &str) -> Result<Self> {
        let expected = Sha256Digest::parse(expected_sha256)?;
        let requested = std::path::absolute(path)?;
        let parent = requested
            .parent()
            .context("reference-index context parent")?;
        let parent_identity = cfe_worker::directory_identity(parent)?;
        let canonical_parent = fs::canonicalize(parent)?;
        let parent_guard = open_parent_guard(&canonical_parent)?;
        ensure!(
            file_identity(&parent_guard)? == parent_identity,
            "reference-index context parent changed"
        );
        let path = canonical_parent.join(
            requested
                .file_name()
                .context("reference-index context filename")?,
        );
        let stamp = cfe_worker::stamp(&path)?;
        ensure!(
            &stamp.digest == expected.as_bytes(),
            "reference-index context stamped SHA-256 differs"
        );
        let bytes = ibcmd_xml::source_tree::read_regular_source_bytes_checked(
            &path,
            &mut source_policy_check,
        )?;
        let indexes = decode(&bytes, expected_sha256)?;
        let captured = Self {
            requested,
            canonical_parent,
            parent_identity,
            _parent_guard: parent_guard,
            path,
            stamp,
            indexes,
        };
        captured.verify()?;
        Ok(captured)
    }

    fn verify(&self) -> Result<()> {
        let parent = self
            .requested
            .parent()
            .context("reference-index context parent")?;
        let verify_parent = || -> Result<()> {
            ensure!(
                fs::canonicalize(parent)? == self.canonical_parent
                    && cfe_worker::directory_identity(parent)? == self.parent_identity
                    && cfe_worker::directory_identity(&self.canonical_parent)?
                        == self.parent_identity,
                "reference-index context parent identity changed"
            );
            Ok(())
        };
        verify_parent()?;
        ensure!(
            cfe_worker::stamp(&self.path)? == self.stamp,
            "reference-index context file identity or bytes changed"
        );
        verify_parent()
    }
}

/// Hidden child route: no DB arguments or process probes, one admitted CFE per
/// process. Recheck the independent parent-bound context before publication.
pub(crate) fn load(
    edited: &Path,
    base: &Path,
    output: &Path,
    version: InfobaseConfigSourceVersion,
    path: &Path,
    expected_sha256: &str,
) -> std::result::Result<LoadReport, LoadError> {
    let context = ContextFile::open(path, expected_sha256)?;
    super::cfe_worker::load_with_index(
        edited,
        base,
        output,
        version,
        &context.indexes,
        true,
        || context.verify(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mssql_dump::extension::ResolvedIndexes;
    use ibcmd_core::storage::Sha256Digest;
    use ibcmd_form_body::MetadataTableStandardAttributes;
    use ibcmd_restructure::brace::Brace;
    use std::{collections::BTreeMap, fs};

    fn fixture() -> ResolvedIndexes {
        ResolvedIndexes {
            type_index: BTreeMap::from([
                ("a".into(), "cfg:CatalogRef.Альфа".into()),
                ("b".into(), "cfg:DocumentRef.Beta".into()),
            ]),
            object_refs: BTreeMap::from([("x".into(), "Catalog.Альфа".into())]),
            catalog_fields: BTreeMap::from([
                (
                    "catalog-a".into(),
                    MetadataTableStandardAttributes {
                        code_length: Some(0),
                        description_length: Some(20),
                        owned: Some(true),
                        hierarchical: Some(false),
                        folder_hierarchy: Some(true),
                        periodical: None,
                    },
                ),
                (
                    "catalog-b".into(),
                    MetadataTableStandardAttributes::default(),
                ),
            ]),
            constant_type_patterns: BTreeMap::from([(
                "const-a".into(),
                Brace::list(vec![
                    Brace::atom("#"),
                    Brace::str("тип \"строка\""),
                    Brace::list(vec![Brace::num(1), Brace::num(2)]),
                ]),
            )]),
            compatibility_mode: Some("Version8_3_27".into()),
            ..ResolvedIndexes::default()
        }
    }

    #[test]
    fn rejects_filesystem_context_instead_of_silently_discarding_it() {
        let mut indexes = fixture();
        indexes.main_source_root = Some(PathBuf::from("main-source"));
        assert!(encode(&indexes).is_err());
        indexes.main_source_root = None;
        indexes
            .form_sources
            .insert("form-id".into(), PathBuf::from("Form.xml"));
        assert!(encode(&indexes).is_err());
    }

    #[test]
    fn canonical_reference_wire_round_trips_every_field_and_exact_hash() {
        let original = fixture();
        let (bytes, hash) = encode(&original).unwrap();
        assert_eq!(hash, Sha256Digest::for_bytes(&bytes).to_string());
        assert_eq!(encode(&original).unwrap(), (bytes.clone(), hash.clone()));
        let restored = decode(&bytes, &hash).unwrap();
        assert_eq!(original.type_index, restored.type_index);
        assert_eq!(original.object_refs, restored.object_refs);
        assert_eq!(original.catalog_fields, restored.catalog_fields);
        assert_eq!(
            original.constant_type_patterns,
            restored.constant_type_patterns
        );
        assert_eq!(original.compatibility_mode, restored.compatibility_mode);
        assert_eq!(encode(&restored).unwrap(), (bytes, hash));
    }

    #[test]
    fn rejects_noncanonical_wrong_schema_duplicate_and_bad_digest() {
        let (bytes, hash) = encode(&fixture()).unwrap();
        let reject = |bad: Vec<u8>| {
            assert!(decode(&bad, &Sha256Digest::for_bytes(&bad).to_string()).is_err())
        };
        assert!(decode(&bytes, &"0".repeat(64)).is_err());
        assert!(decode(&bytes, &hash.to_uppercase()).is_err());
        let mut spaced = bytes.clone();
        spaced.push(b' ');
        reject(spaced);
        let text = String::from_utf8(bytes.clone()).unwrap();
        reject(
            text.replacen("\"version\":1", "\"version\":2", 1)
                .into_bytes(),
        );
        reject(
            text.replacen("\"version\":1", "\"extra\":0,\"version\":1", 1)
                .into_bytes(),
        );
        reject(
            text.replacen("\"version\":1", "\"version\":1,\"version\":1", 1)
                .into_bytes(),
        );
        let mut wire: Wire = serde_json::from_slice(&bytes).unwrap();
        wire.type_index.push(wire.type_index[0].clone());
        reject(serde_json::to_vec(&wire).unwrap());
        let mut wire: Wire = serde_json::from_slice(&bytes).unwrap();
        wire.type_index.reverse();
        reject(serde_json::to_vec(&wire).unwrap());
        let mut wire: Wire = serde_json::from_slice(&bytes).unwrap();
        wire.constant_type_patterns[0].1.push(' ');
        reject(serde_json::to_vec(&wire).unwrap());
    }

    #[test]
    fn context_custody_rechecks_exact_bytes_and_file_identity() {
        let work = crate::test_scratch::TestScratch::new("reference-index-wire");
        let path = work.join("index.json");
        let (bytes, hash) = encode(&fixture()).unwrap();
        fs::write(&path, &bytes).unwrap();
        let context = ContextFile::open(&path, &hash).unwrap();
        context.verify().unwrap();
        fs::write(&path, b"different").unwrap();
        assert!(context.verify().is_err());
        drop(context);
        fs::write(&path, &bytes).unwrap();
        let context = ContextFile::open(&path, &hash).unwrap();
        // The original is retained, so a replacement cannot reuse its identity.
        fs::rename(&path, work.join("previous.json")).unwrap();
        fs::write(&path, &bytes).unwrap();
        assert!(context.verify().is_err());
    }
}
