//! Positive admission of the ordinary CF and contextual CFE Source routes.
//!
//! The destination suffix and the source's size do not identify the base.
//! Inspect the archive index and only its root, named Configuration descriptor,
//! version and versions payloads, or the contextual CFE's typed manifest.
//! Legacy CFE, external and unclassified research carriers keep their old route.

use anyhow::{Context, Result, ensure};
use ibcmd_core::{
    limits::ResourceLimits, source_policy::SourceOperationPolicy, storage::StorageBuildError,
};
use ibcmd_restructure::{
    brace::{NIL_UUID, parse_row_strict},
    configuration_service::{parse_root_plain, parse_version_plain, validate_cf_versions_plain},
    service_cache::configuration_rows::{ROOT, VERSION, VERSIONS},
};
use ibcmd_schema::extension_registry::{CONFIGINFO_STORAGE_NAME, ExtensionCreationProfile};
use ibcmd_v8::reader::{ContainerIndex, StreamingReader};
use std::{
    fs,
    io::{Read, Seek},
    path::Path,
};

type Check<'a> = dyn FnMut() -> Result<(), StorageBuildError> + 'a;

pub(super) fn is_main(path: &Path) -> Result<bool> {
    let file =
        fs::File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let limits = ResourceLimits::for_input_bytes(file.metadata()?.len());
    is_main_checked(file, limits, &mut super::source_policy_check)
        .with_context(|| format!("failed to read base `{}`", path.display()))
}

pub(super) fn contextual_cfe_policy(
    path: &Path,
    version: crate::legacy_version::InfobaseConfigSourceVersion,
) -> Result<SourceOperationPolicy> {
    let source = fs::File::open(path)?;
    let limits = ResourceLimits::for_input_bytes(source.metadata()?.len());
    contextual_cfe_policy_checked(source, limits, version, &mut super::source_policy_check)
        .with_context(|| format!("failed to admit contextual CFE `{}`", path.display()))
}

fn contextual_cfe_policy_checked<R: Read + Seek>(
    source: R,
    limits: ResourceLimits,
    version: crate::legacy_version::InfobaseConfigSourceVersion,
    check: &mut Check<'_>,
) -> Result<SourceOperationPolicy> {
    let mut reader =
        StreamingReader::open_with_policy(source, limits, SourceOperationPolicy::Source, check)?;
    let index = reader.index();
    let selected = unique_entry(index, CONFIGINFO_STORAGE_NAME, check)?
        .context("--base-source requires a CFE with configinfo")?;
    ensure!(
        index.entries[selected].name == CONFIGINFO_STORAGE_NAME,
        "noncanonical CFE manifest row name"
    );
    for entry in &index.entries {
        check()?;
        ensure!(
            ![ROOT, VERSION, VERSIONS, "copyinfo"]
                .iter()
                .any(|service| service.eq_ignore_ascii_case(entry.name.trim_end_matches(' '))),
            "mixed CF/external and CFE service rows"
        );
    }
    let packed = reader
        .read_entry_data_checked(selected, check)?
        .context("CFE manifest has no payload")?;
    let plain = super::source_overlay::unpack(&packed, check)?;
    let manifest = crate::mssql_extension_stage::validate_container_configinfo_manifest(&plain)?;
    check()?;
    let Some(profile) = ExtensionCreationProfile::from_storage_format(manifest.storage_format)
    else {
        // Older, positively classified standalone carriers retain their
        // existing compatibility exporter and compiler, not Source staging.
        return Ok(SourceOperationPolicy::Bounded);
    };
    ensure!(
        !manifest.identity.configuration_id.is_nil(),
        "nil contextual CFE root"
    );
    ensure!(
        profile.xml_dialect() == version.as_str(),
        "requested XML dialect differs from the contextual CFE profile"
    );
    Ok(SourceOperationPolicy::Source)
}

pub(super) fn unique_entry(
    index: &ContainerIndex,
    name: &str,
    check: &mut Check<'_>,
) -> Result<Option<usize>> {
    let mut found = None;
    for (number, entry) in index.entries.iter().enumerate() {
        check()?;
        if entry.name.eq_ignore_ascii_case(name) {
            ensure!(
                found.replace(number).is_none(),
                "duplicate base entry `{name}`"
            );
        }
    }
    Ok(found)
}

/// Unsupported record shapes are not main-CF proof. Checked resource failures,
/// however, are terminal, never a reason to try the compatibility decoder.
fn typed_or_unproven<T>(result: Result<T>, check: &mut Check<'_>) -> Result<Option<T>> {
    check()?;
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error)
            if crate::resource_diagnostics::source_resource_failure(error.as_ref()).is_some() =>
        {
            Err(error)
        }
        Err(_) => Ok(None),
    }
}

fn plain<R: Read + Seek>(
    reader: &mut StreamingReader<R>,
    index: usize,
    check: &mut Check<'_>,
) -> Result<Option<Vec<u8>>> {
    let Some(packed) = reader.read_entry_data_checked(index, check)? else {
        return Ok(None);
    };
    typed_or_unproven(super::source_overlay::unpack(&packed, check), check)
}

fn is_main_checked<R: Read + Seek>(
    source: R,
    limits: ResourceLimits,
    check: &mut Check<'_>,
) -> Result<bool> {
    let mut reader =
        StreamingReader::open_with_policy(source, limits, SourceOperationPolicy::Source, check)?;
    for entry in &reader.index().entries {
        check()?;
        if entry.name.eq_ignore_ascii_case("configinfo")
            || entry.name.eq_ignore_ascii_case("copyinfo")
        {
            return Ok(false);
        }
    }
    let (Some(root_index), Some(version_index), Some(versions_index)) = (
        unique_entry(reader.index(), ROOT, check)?,
        unique_entry(reader.index(), VERSION, check)?,
        unique_entry(reader.index(), VERSIONS, check)?,
    ) else {
        return Ok(false);
    };
    let Some(root) = plain(&mut reader, root_index, check)? else {
        return Ok(false);
    };
    let Some(root) = typed_or_unproven(parse_root_plain(&root), check)? else {
        return Ok(false);
    };
    if root.configuration_uuid == NIL_UUID {
        return Ok(false);
    }
    let Some(descriptor_index) = unique_entry(reader.index(), &root.configuration_uuid, check)?
    else {
        return Ok(false);
    };
    let Some(descriptor) = plain(&mut reader, descriptor_index, check)? else {
        return Ok(false);
    };
    let Some(facts) = typed_or_unproven(
        parse_row_strict(&descriptor)
            .and_then(|row| crate::metadata_model::root::export::configuration_service_facts(&row)),
        check,
    )?
    else {
        return Ok(false);
    };
    if facts.uuid != root.configuration_uuid {
        return Ok(false);
    }
    let Some(version) = plain(&mut reader, version_index, check)? else {
        return Ok(false);
    };
    if typed_or_unproven(parse_version_plain(&version), check)?.is_none() {
        return Ok(false);
    }
    let Some(versions) = plain(&mut reader, versions_index, check)? else {
        return Ok(false);
    };
    Ok(typed_or_unproven(
        validate_cf_versions_plain(
            &versions,
            reader
                .index()
                .entries
                .iter()
                .map(|entry| entry.name.as_str()),
        ),
        check,
    )?
    .is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_v8::writer::{Format15Document, Format15Element, write_format15_to_vec};
    use std::io::Cursor;

    fn fixture(relative: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(relative)
    }

    #[test]
    fn recognizes_actual_main_descriptors_but_not_compatibility_archives() {
        for relative in ["full-matrix/configuration.cf", "file-infobase/tiny.cf"] {
            assert!(is_main(&fixture(relative)).unwrap(), "{relative}");
        }
        for relative in [
            "external/adopted/form_events/input.cfe",
            "external/variants/no_copyinfo/input.epf",
            "external/test_report/input.erf",
        ] {
            assert!(!is_main(&fixture(relative)).unwrap(), "{relative}");
        }
    }

    #[test]
    fn contextual_cfe_admits_only_the_measured_matching_modern_profiles() {
        use crate::legacy_version::InfobaseConfigSourceVersion::{V2_20, V2_21};
        for (platform, dialect, other) in
            [("8.3.27.2214", V2_20, V2_21), ("8.5.1.1529", V2_21, V2_20)]
        {
            let path = fixture(&format!(
                "1c-fixtures/coverage/{platform}/extensions/combined-real-world/variants/CovCombined.cfe.b64"
            ));
            let encoded = fs::read_to_string(path).unwrap();
            let bytes = ibcmd_1c_text::decode_base64_mime(&encoded).unwrap();
            let classify = |version| {
                contextual_cfe_policy_checked(
                    Cursor::new(&bytes),
                    ResourceLimits::for_input_bytes(bytes.len() as u64),
                    version,
                    &mut || Ok(()),
                )
            };
            assert_eq!(classify(dialect).unwrap(), SourceOperationPolicy::Source);
            assert!(classify(other).is_err());
        }
    }

    #[test]
    fn root_identity_standard_rows_and_compatibility_markers_bind_main_proof() {
        let mut reader = StreamingReader::open_default(
            fs::File::open(fixture("file-infobase/tiny.cf")).unwrap(),
        )
        .unwrap();
        let mut entries = Vec::new();
        let mut root = String::new();
        for index in 0..reader.index().entries.len() {
            let name = reader.index().entries[index].name.clone();
            let data = reader
                .read_entry_data_checked(index, &mut || Ok(()))
                .unwrap();
            if name == ROOT {
                root = parse_root_plain(
                    &super::super::source_overlay::unpack(data.as_deref().unwrap(), &mut || Ok(()))
                        .unwrap(),
                )
                .unwrap()
                .configuration_uuid;
            }
            entries.push((name, data));
        }
        assert!(!root.is_empty());
        let classify = |entries: &[(String, Option<Vec<u8>>)]| {
            let document = Format15Document::new(
                5,
                entries
                    .iter()
                    .map(|(name, data)| Format15Element::named(name, data.clone()))
                    .collect(),
            );
            let bytes = write_format15_to_vec(&document).unwrap();
            is_main_checked(
                Cursor::new(&bytes),
                ResourceLimits::for_input_bytes(bytes.len() as u64),
                &mut || Ok(()),
            )
        };
        assert!(classify(&entries).unwrap());
        let packed = |text: String| ibcmd_module_blob::deflate_raw(text.as_bytes()).unwrap();
        let mut signed = entries.clone();
        signed.iter_mut().find(|(name, _)| name == ROOT).unwrap().1 =
            Some(packed(format!("{{2,{root},#base64:YWJj}}")));
        assert!(
            classify(&signed).unwrap(),
            "opaque supplier signature is allowed"
        );
        let mut wrong_descriptor = entries.clone();
        wrong_descriptor
            .iter_mut()
            .find(|(name, _)| name == &root)
            .unwrap()
            .1 = Some(packed(
            "{2,{00000000-0000-0000-0000-000000000001},0}".into(),
        ));
        assert!(!classify(&wrong_descriptor).unwrap());
        for service in [ROOT, VERSION, VERSIONS, root.as_str()] {
            let mut missing = entries.clone();
            missing.retain(|(name, _)| name != service);
            assert!(!classify(&missing).unwrap(), "missing {service}");
        }
        for marker in ["configinfo", "CopyInfo"] {
            let mut marked = entries.clone();
            marked.push((marker.into(), None));
            assert!(!classify(&marked).unwrap(), "{marker}");
        }
        let mut unknown_version = entries.clone();
        unknown_version
            .iter_mut()
            .find(|(name, _)| name == VERSION)
            .unwrap()
            .1 = Some(packed("{{999,0,{1,0}}}".into()));
        assert!(!classify(&unknown_version).unwrap());
        let mut duplicate_root = entries;
        duplicate_root.push(("ROOT".into(), None));
        assert!(classify(&duplicate_root).is_err());
    }

    #[test]
    fn resource_failure_is_never_an_unproven_compatibility_result() {
        for case in crate::resource_diagnostics::test_cases::cases() {
            let result = typed_or_unproven::<()>(Err(case.error), &mut || Ok(()));
            if let Some(code) = case.expected {
                let error = result.unwrap_err();
                let (kind, _) =
                    crate::resource_diagnostics::source_resource_failure(error.as_ref()).unwrap();
                assert_eq!(kind.diagnostic_code(), code, "{}", case.label);
            } else {
                assert!(result.unwrap().is_none(), "{}", case.label);
            }
        }
        let result = is_main_checked(
            Cursor::new(Vec::<u8>::new()),
            ResourceLimits::default(),
            &mut || Err(StorageBuildError::Interrupted("test cancellation".into())),
        );
        let error = result.unwrap_err();
        assert_eq!(
            crate::resource_diagnostics::source_resource_failure(error.as_ref())
                .unwrap()
                .0
                .diagnostic_code(),
            "operation_interrupted"
        );
    }
}
