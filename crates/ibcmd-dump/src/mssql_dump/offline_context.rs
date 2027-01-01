use super::*;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Component, Path},
};

/// Bumped to 2 when the declared type of every metadata field joined the
/// context: a trace run that lacked it would resolve fewer bound chains than
/// the production export does, and an offline harness that silently differs
/// from production is worse than no harness.
///
/// Bumped to 3 when the ordered master dimensions of every information register
/// joined it, for the same reason.
///
/// Version 4 includes the stored form header revisions used by DataPath resolution.
pub(crate) const OFFLINE_FORM_CONTEXT_SCHEMA_VERSION: u32 = 4;

/// Reuses the production metadata-text builders for a saved `Config_inflated`
/// corpus. It intentionally accepts only already-inflated UTF-8 text rows.
pub struct OfflineFormContextFactory;

#[allow(dead_code)]
#[derive(Debug)]
pub struct OfflineFormContext {
    #[doc(hidden)]
    pub type_index: BTreeMap<String, String>,
    #[doc(hidden)]
    pub dcs_type_index: DcsTypeIndex,
    #[doc(hidden)]
    pub object_refs: BTreeMap<String, String>,
    #[doc(hidden)]
    pub field_type_refs: Arc<BTreeMap<String, String>>,
    #[doc(hidden)]
    pub information_register_field_refs: InformationRegisterFieldReferenceIndex,
    #[doc(hidden)]
    pub information_register_master_dimensions: Arc<InformationRegisterMasterDimensionIndex>,
    #[doc(hidden)]
    pub form_owner_references: BTreeMap<String, String>,
    #[doc(hidden)]
    pub form_header_revisions: BTreeMap<String, ibcmd_format_schema::md_object::MdHeaderRevision>,
    pub summary: OfflineFormContextSummary,
}

#[derive(Debug, Clone, Serialize, Eq, PartialEq)]
pub struct OfflineFormContextSummary {
    pub(crate) schema_version: u32,
    pub(crate) source_commit: Option<String>,
    pub(crate) input_rows: usize,
    pub(crate) metadata_rows: usize,
    pub(crate) type_index_entries: usize,
    pub(crate) dcs_type_index_entries: usize,
    pub(crate) object_ref_entries: usize,
    pub(crate) field_type_ref_entries: usize,
    pub(crate) information_register_field_ref_entries: usize,
    pub(crate) information_register_master_dimension_entries: usize,
    pub(crate) form_owner_entries: usize,
    pub(crate) type_collisions: usize,
    pub(crate) warnings: Vec<String>,
    pub(crate) errors: Vec<String>,
    pub(crate) sha256: String,
}

impl OfflineFormContextFactory {
    pub fn from_run_root(
        run_root: &Path,
        source_commit: Option<String>,
    ) -> Result<OfflineFormContext> {
        Self::from_dump_dir(&run_root.join("candidate_dump"), source_commit)
    }

    /// Like [`Self::from_run_root`], for a dump directory itself (the one
    /// holding `manifest.json` and `Config_inflated/`).
    pub fn from_dump_dir(
        dump_dir: &Path,
        source_commit: Option<String>,
    ) -> Result<OfflineFormContext> {
        let manifest_path = dump_dir.join("manifest.json");
        let manifest: Value = serde_json::from_slice(
            &fs::read(&manifest_path)
                .with_context(|| format!("read {}", manifest_path.display()))?,
        )?;
        let mut rows = Vec::new();
        for table in manifest
            .get("tables")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("manifest.tables missing"))?
        {
            for row in table
                .get("rows")
                .and_then(Value::as_array)
                .ok_or_else(|| anyhow!("manifest rows missing"))?
            {
                let (Some(file_name), Some(inflated)) = (
                    row.get("file_name").and_then(Value::as_str),
                    row.get("inflated_path").and_then(Value::as_str),
                ) else {
                    continue;
                };
                let path = Path::new(inflated);
                if path.is_absolute()
                    || path.components().any(|c| {
                        matches!(
                            c,
                            Component::ParentDir | Component::RootDir | Component::Prefix(_)
                        )
                    })
                {
                    bail!("unsafe inflated path: {inflated}");
                }
                if !inflated.starts_with("Config_inflated/")
                    && !inflated.starts_with("Config_inflated\\")
                {
                    bail!("unexpected inflated path: {inflated}");
                }
                // Production metadata indexers intentionally ignore dotted body/module rows.
                // Do this before UTF-8 decoding: those rows may be binary blobs.
                if file_name.contains('.') {
                    continue;
                }
                rows.push((
                    file_name.to_string(),
                    fs::read_to_string(dump_dir.join(path))
                        .with_context(|| format!("read inflated {inflated}"))?,
                ));
            }
        }
        Self::from_plain_rows(rows, source_commit)
    }
    #[doc(hidden)]
    pub fn from_plain_rows(
        rows: impl IntoIterator<Item = (String, String)>,
        source_commit: Option<String>,
    ) -> Result<OfflineFormContext> {
        let mut rows = rows
            .into_iter()
            .filter(|(file_name, _)| !file_name.contains('.'))
            .collect::<Vec<_>>();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        if rows.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            bail!("offline context has duplicate Config row file names");
        }
        let mut metadata = Vec::new();
        let errors = Vec::new();
        let mut warnings = Vec::new();
        for (file_name, text) in &rows {
            match metadata_text_row_audit_from_text(
                file_name,
                text.trim_start_matches('\u{feff}').to_string(),
            ) {
                MetadataTextRowAudit::Extracted(mut row) => {
                    normalize_direct_form_metadata(&mut row);
                    metadata.push(row);
                }
                MetadataTextRowAudit::ExtractedWithWarning(mut row, miss) => {
                    warnings.push(format!("{}:{}", miss.file_name, miss.reason.as_str()));
                    normalize_direct_form_metadata(&mut row);
                    metadata.push(row);
                }
                MetadataTextRowAudit::Miss(miss) => {
                    bail!(
                        "offline context incomplete at {}:{}",
                        miss.file_name,
                        miss.reason.as_str()
                    );
                }
            }
        }
        validate_index_header_revisions(&metadata)?;
        let indexes = build_metadata_type_indexes_from_texts(&metadata);
        if !indexes.reference_collisions.is_empty() {
            bail!(
                "offline context has {} type-index collisions",
                indexes.reference_collisions.len()
            );
        }
        let type_index = indexes.references;
        let object_indexes = build_metadata_object_reference_indexes_from_texts(&metadata);
        let object_refs = object_indexes.references;
        let field_type_refs = Arc::new(build_metadata_field_type_reference_index_from_texts(
            &metadata,
            &type_index,
            &object_indexes.reused_references,
        ));
        let defined = build_metadata_type_set_leaf_index_from_texts(&metadata, &type_index);
        let information_register_field_refs =
            build_information_register_field_reference_index_from_texts(
                &metadata,
                &type_index,
                &defined,
            );
        let form_refs = build_complete_form_source_reference_index(&metadata);
        // The offline harness models the default `--source-version 2.20`, so raw
        // data paths are not preserved -- the same argument production passes.
        let information_register_master_dimensions = Arc::new(
            build_information_register_master_dimension_index_from_texts(
                &metadata,
                &type_index,
                &object_refs,
                &form_refs,
                false,
            ),
        );
        let form_owner_references = form_refs
            .into_iter()
            .filter_map(|(id, reference)| {
                form_owner_reference_name(&reference).map(|owner| (id, owner))
            })
            .collect::<BTreeMap<_, _>>();
        let form_header_revisions = declared_form_types(&metadata)
            .into_iter()
            .filter_map(|(id, (_, revision))| revision.map(|revision| (id, revision)))
            .collect::<BTreeMap<_, _>>();
        let dcs_type_index = indexes.dcs;
        let mut canonical = Vec::new();
        for (key, value) in &type_index {
            canonical.push(format!("type\0{key}\0{value}"));
        }
        for (key, value) in &object_refs {
            canonical.push(format!("object\0{key}\0{value}"));
        }
        for (key, value) in field_type_refs.iter() {
            canonical.push(format!("fieldtype\0{key}\0{value}"));
        }
        for (key, value) in &form_owner_references {
            canonical.push(format!("owner\0{key}\0{value}"));
        }
        for (key, revision) in &form_header_revisions {
            canonical.push(format!("formheader\0{key}\0{}", revision.tag()));
        }
        for (key, value) in &dcs_type_index {
            let value = match value {
                DcsTypeResolution::KeepId => "keep".to_string(),
                DcsTypeResolution::Type { qname } => format!("type:{qname}"),
                DcsTypeResolution::TypeSet { qname } => format!("set:{qname}"),
            };
            canonical.push(format!("dcs\0{key}\0{value}"));
        }
        for (register, fields) in &information_register_field_refs {
            let mut fields = fields
                .iter()
                .map(|field| {
                    format!(
                        "{}:{}",
                        field.field_reference,
                        field
                            .value_owner_references
                            .iter()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(",")
                    )
                })
                .collect::<Vec<_>>();
            fields.sort();
            for field in fields {
                canonical.push(format!("ir\0{register}\0{field}"));
            }
        }
        for (register, dimensions) in information_register_master_dimensions.iter() {
            canonical.push(format!("irmaster\0{register}\0{}", dimensions.join(",")));
        }
        for warning in &warnings {
            canonical.push(format!("warning\0{warning}"));
        }
        for error in &errors {
            canonical.push(format!("error\0{error}"));
        }
        canonical.sort();
        let mut hasher = Sha256::new();
        hasher.update(format!(
            "offline-form-context/v{}\0",
            OFFLINE_FORM_CONTEXT_SCHEMA_VERSION
        ));
        for line in canonical {
            hasher.update(line.as_bytes());
            hasher.update(b"\n");
        }
        let summary = OfflineFormContextSummary {
            schema_version: OFFLINE_FORM_CONTEXT_SCHEMA_VERSION,
            source_commit,
            input_rows: rows.len(),
            metadata_rows: metadata.len(),
            type_index_entries: type_index.len(),
            dcs_type_index_entries: dcs_type_index.len(),
            object_ref_entries: object_refs.len(),
            field_type_ref_entries: field_type_refs.len(),
            information_register_field_ref_entries: information_register_field_refs.len(),
            information_register_master_dimension_entries: information_register_master_dimensions
                .len(),
            form_owner_entries: form_owner_references.len(),
            type_collisions: 0,
            warnings,
            errors,
            sha256: format!("{:x}", hasher.finalize()),
        };
        Ok(OfflineFormContext {
            type_index,
            dcs_type_index,
            object_refs,
            field_type_refs,
            information_register_field_refs,
            information_register_master_dimensions,
            form_owner_references,
            form_header_revisions,
            summary,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_context_matches_empty_production_builders_and_is_deterministic() {
        let first = OfflineFormContextFactory::from_plain_rows(
            Vec::<(String, String)>::new(),
            Some("abc".to_string()),
        )
        .unwrap();
        let second = OfflineFormContextFactory::from_plain_rows(
            Vec::<(String, String)>::new(),
            Some("abc".to_string()),
        )
        .unwrap();
        let direct = build_metadata_type_indexes_from_texts(&[]);
        assert_eq!(first.type_index, direct.references);
        assert_eq!(first.dcs_type_index, direct.dcs);
        assert_eq!(
            first.object_refs,
            build_metadata_object_reference_index_from_texts(&[])
        );
        assert_eq!(first.summary, second.summary);
    }

    #[test]
    fn offline_context_rejects_duplicate_file_name_fail_closed() {
        let error = OfflineFormContextFactory::from_plain_rows(
            vec![
                ("same".to_string(), "x".to_string()),
                ("same".to_string(), "y".to_string()),
            ],
            None,
        )
        .expect_err("duplicate rows must not choose an arbitrary context");
        assert!(error.to_string().contains("duplicate"));
    }

    #[test]
    fn offline_context_records_structural_warnings_and_skips_dotted_body() {
        let warned = OfflineFormContextFactory::from_plain_rows(
            vec![("eligible".to_string(), "broken".to_string())],
            None,
        )
        .unwrap();
        assert_eq!(warned.summary.input_rows, 1);
        assert_eq!(warned.summary.metadata_rows, 1);
        assert_eq!(
            warned.summary.warnings,
            vec!["eligible:object_code".to_string()]
        );

        let skipped = OfflineFormContextFactory::from_plain_rows(
            vec![("eligible.0".to_string(), "broken".to_string())],
            None,
        )
        .unwrap();
        assert_eq!(skipped.summary.input_rows, 0);
        assert_eq!(skipped.summary.metadata_rows, 0);
        assert!(skipped.summary.warnings.is_empty());
    }

    #[test]
    fn offline_context_matches_non_empty_production_form_owner_builders() {
        let owner_uuid = "11111111-1111-4111-8111-111111111111";
        let form_uuid = "44444444-4444-4444-8444-444444444441";
        let form_list_marker = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let owner_text = format!(
            "{{1,{{33,{{3,{{1,0,{owner_uuid}}},\"ExecutorTask\",{{1,\"en\",\"Executor task\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,0,0,0,0}},{{{form_list_marker},1,{form_uuid}}}}}"
        );
        let form_text = format!(
            "{{1,{{14,{{3,{{1,0,{form_uuid}}},\"ChoiceForm\",{{1,\"en\",\"Choice form\"}},\"\",0,0,00000000-0000-0000-0000-000000000000,0}},0,1,{{2,{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,1}},{{\"#\",1708fdaa-cbce-4289-b373-07a5a74bee91,2}}}},0}},0}}"
        );
        let input = vec![
            (form_uuid.to_string(), form_text.clone()),
            (owner_uuid.to_string(), owner_text.clone()),
        ];
        let context =
            OfflineFormContextFactory::from_plain_rows(input.clone(), Some("fixture".into()))
                .unwrap();
        let reversed = OfflineFormContextFactory::from_plain_rows(
            input.into_iter().rev(),
            Some("fixture".into()),
        )
        .unwrap();

        let mut direct_rows = vec![
            metadata_text_row_from_text(owner_uuid, owner_text).unwrap(),
            metadata_text_row_from_text(form_uuid, form_text).unwrap(),
        ];
        direct_rows.iter_mut().for_each(|row| {
            normalize_direct_form_metadata(row);
        });
        let direct_types = build_metadata_type_indexes_from_texts(&direct_rows);
        assert_eq!(context.type_index, direct_types.references);
        assert_eq!(context.dcs_type_index, direct_types.dcs);
        assert_eq!(
            context.object_refs,
            build_metadata_object_reference_index_from_texts(&direct_rows)
        );
        assert_eq!(
            context
                .form_owner_references
                .get(form_uuid)
                .map(String::as_str),
            Some("Task.ExecutorTask")
        );
        assert_eq!(context.summary.sha256, reversed.summary.sha256);
    }

    #[test]
    fn saved_run_skips_dotted_binary_before_utf8_decode() {
        let root =
            std::env::temp_dir().join(format!("ibcmd-offline-context-{}", uuid::Uuid::new_v4()));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        let dump = root.join("candidate_dump");
        let inflated = dump.join("Config_inflated");
        fs::create_dir_all(&inflated).unwrap();
        fs::write(inflated.join("metadata.txt"), "broken").unwrap();
        fs::write(inflated.join("body.txt"), [0xff, 0xfe, 0xfd]).unwrap();
        let manifest = serde_json::json!({
            "tables": [{
                "rows": [
                    {
                        "file_name": "eligible",
                        "inflated_path": "Config_inflated/metadata.txt"
                    },
                    {
                        "file_name": "eligible.1",
                        "inflated_path": "Config_inflated/body.txt"
                    }
                ]
            }]
        });
        fs::write(
            dump.join("manifest.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();

        let context = OfflineFormContextFactory::from_run_root(&root, None).unwrap();
        assert_eq!(context.summary.input_rows, 1);
        assert_eq!(context.summary.metadata_rows, 1);
        assert_eq!(context.summary.warnings.len(), 1);
    }
}
