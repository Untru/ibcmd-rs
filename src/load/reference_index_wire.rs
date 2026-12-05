//! Private deterministic reference projection for an isolated CFE compiler.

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
        }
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
