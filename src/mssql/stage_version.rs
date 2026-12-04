//! Derive the independently stored service version from a retained root edit.
//! Shared semantic projection with the File/PG source planner; no SQL-specific
//! compatibility feature guesses.

use super::{PreparedMetadataObjectStage, stage_resources::StageResources};
use anyhow::{Result, ensure};
use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding};
use ibcmd_core::limits::ResourceLimits;
use ibcmd_metadata_model::metadata_model::root::{project_palette_version, render_version_row};
use ibcmd_restructure::service_cache::configuration_rows as rows;
use ibcmd_restructure::{brace::parse_row_strict, configuration_service::parse_root_plain};
use ibcmd_schema::configuration_root::ConfigurationTextPropertiesLayout;

pub(super) fn projected_version(
    objects: &[PreparedMetadataObjectStage],
    resources: StageResources,
    fetch: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Option<Vec<u8>>> {
    let mut roots = objects.iter().filter(|object| {
        object.kind == ConfigurationTextPropertiesLayout::KIND && !object.metadata_blob.is_empty()
    });
    let Some(root) = roots.next() else {
        return Ok(None);
    };
    ensure!(
        roots.next().is_none(),
        "multiple prepared Configuration roots"
    );
    project_retained_root_version(&root.object_id, &root.metadata_blob, resources, fetch)
}

fn decode(resources: StageResources, packed: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = PayloadDecoder::with_policy(
        ResourceLimits::for_input_bytes(packed.len() as u64),
        resources.policy,
    );
    Ok(decoder
        .decode_with_check(PayloadEncoding::RawDeflate, packed, &mut || {
            resources.check()
        })?
        .into_bytes())
}

fn project_retained_root_version(
    object_id: &str,
    prepared_blob: &[u8],
    resources: StageResources,
    mut fetch: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Option<Vec<u8>>> {
    resources.check()?;
    let pointer = parse_root_plain(&decode(resources, &fetch(rows::ROOT)?)?)?;
    ensure!(
        pointer.configuration_uuid.eq_ignore_ascii_case(object_id),
        "prepared Configuration identity does not match the active root pointer"
    );
    let before = parse_row_strict(&decode(resources, &fetch(&pointer.configuration_uuid)?)?)?;
    let after = parse_row_strict(&decode(resources, prepared_blob)?)?;
    let old_version = decode(resources, &fetch(rows::VERSION)?)?;
    project_palette_version(&before, &after, &old_version)?
        .map(|version| resources.deflate(&render_version_row(&version)))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_metadata_model::metadata_model::{DescriptorContext, compile_descriptor, root};
    use ibcmd_restructure::configuration_service::{
        ConfigurationVersion, ConfigurationVersionFormat, parse_version_plain,
    };
    use std::{path::PathBuf, sync::Arc};

    const EMPTY: &[u8] =
        include_bytes!("../../tests/fixtures/file-infobase/empty-xml-8.5.1/Configuration.xml");
    const LANGUAGE: &[u8] =
        include_bytes!("../../tests/fixtures/file-infobase/empty-xml-8.5.1/Languages/Русский.xml");
    const PALETTE: &[u8] = include_bytes!(
        "../../tests/fixtures/1c-fixtures/coverage/8.5.1.1529/combined/native/PaletteColors/CovTemplate.xml"
    );

    fn compiled_root(resources: StageResources, palette: bool) -> Vec<u8> {
        let dir = PathBuf::from("closed-palette-root");
        let path = dir.join("Configuration.xml");
        let mut xml = String::from_utf8(EMPTY.to_vec()).unwrap();
        if palette {
            assert_eq!(xml.matches("</ChildObjects>").count(), 1);
            xml = xml.replace(
                "</ChildObjects>",
                "<PaletteColor>CovTemplate</PaletteColor></ChildObjects>",
            );
        }
        let xml = Arc::new(xml.into_bytes());
        let mut files = vec![
            (path.clone(), xml.clone()),
            (
                dir.join("Languages/Русский.xml"),
                Arc::new(LANGUAGE.to_vec()),
            ),
        ];
        if palette {
            files.push((
                dir.join("PaletteColors/CovTemplate.xml"),
                Arc::new(PALETTE.to_vec()),
            ));
        }
        let context = DescriptorContext::with_closed_files(
            &dir,
            "2.21",
            &files,
            root::ConfigurationShape::V76,
        )
        .unwrap();
        let plain = compile_descriptor("Configuration", &path, &xml, &context).unwrap();
        resources.deflate(&plain).unwrap()
    }

    #[test]
    fn mssql_stage_version_projects_first_and_last_palette_membership() {
        let resources = StageResources::source(&|| Ok(()));
        let facts = root::configuration_facts(EMPTY).unwrap();
        let pointer = resources.deflate(&root::root_row(&facts)).unwrap();
        let empty = compiled_root(resources, false);
        let with_palette = compiled_root(resources, true);
        let no_features = ConfigurationVersion {
            format: ConfigurationVersionFormat::V217,
            compatibility: facts.compatibility,
            features: vec![],
        };
        let original = resources
            .deflate(&render_version_row(&no_features))
            .unwrap();
        let project = |before: &[u8], after: &[u8], active_version: &[u8]| {
            project_retained_root_version(&facts.uuid, after, resources, |name| {
                Ok(match name {
                    rows::ROOT => pointer.clone(),
                    rows::VERSION => active_version.to_vec(),
                    id if id == facts.uuid => before.to_vec(),
                    _ => panic!("unexpected Config fetch: {name}"),
                })
            })
        };
        let added = project(&empty, &with_palette, &original).unwrap().unwrap();
        let added_plain = decode(resources, &added).unwrap();
        let added_version = parse_version_plain(&added_plain).unwrap();
        assert_eq!(added_version.format, ConfigurationVersionFormat::V217);
        assert_eq!(added_version.compatibility, facts.compatibility);
        assert_eq!(
            added_version.features,
            [ibcmd_platform::feature_uuid(ibcmd_platform::FEATURE_PALETTE_COLORS).unwrap()]
        );
        let removed = project(&with_palette, &empty, &added).unwrap().unwrap();
        let removed_version = parse_version_plain(&decode(resources, &removed).unwrap()).unwrap();
        assert_eq!(
            removed_version,
            ConfigurationVersion {
                format: ConfigurationVersionFormat::V216,
                ..no_features
            }
        );
        assert!(project(&empty, &empty, &original).unwrap().is_none());
        assert!(
            project(&with_palette, &with_palette, &added)
                .unwrap()
                .is_none()
        );
        assert!(project(&with_palette, &empty, &original).is_err());
        let mut corrupt = with_palette.clone();
        corrupt.push(0);
        assert!(project(&empty, &corrupt, &original).is_err());
    }

    #[test]
    fn no_changed_root_requires_no_service_reads() {
        let result = projected_version(&[], StageResources::bounded(), |_| {
            panic!("stage without a changed root must not fetch service rows")
        })
        .unwrap();
        assert!(result.is_none());
    }
}
