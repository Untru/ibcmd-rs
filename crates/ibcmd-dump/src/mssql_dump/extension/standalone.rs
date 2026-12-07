//! Preflight the measured standalone root/Language/CommonModule graph before
//! the shared extension writer is allowed to create any output paths.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::assets::{SourceAssetCodec, SourceAssetRegistry};
use ibcmd_metadata_model::metadata_model::{
    export::object_names, root::export::configuration_service_facts,
};
use ibcmd_restructure::{brace::parse_row_strict, configuration_service::inflate_complete_row};
use ibcmd_schema::metadata_kind::{COMMON_MODULE_KIND, LANGUAGE_KIND};
use uuid::Uuid;

use super::{normalize_descriptor, normalize_row, validate_cfe_root_descriptor};
use crate::mssql_dump::metadata::metadata_text_row_from_blob;

fn require_portable_paths(
    paths: &BTreeSet<PathBuf>,
    validate_component: &impl Fn(&str) -> Result<()>,
) -> Result<()> {
    let mut census = BTreeMap::new();
    for path in paths {
        for component in path.components() {
            let std::path::Component::Normal(component) = component else {
                anyhow::bail!("unclassified standalone CFE source path");
            };
            validate_component(component.to_str().context("non-UTF8 CFE source path")?)?;
        }
        for ancestor in path.ancestors().filter(|p| *p != Path::new("")) {
            let folded = ancestor
                .to_str()
                .context("non-UTF8 CFE source path")?
                .replace('\\', "/")
                .to_lowercase();
            let entry = (ancestor.to_owned(), ancestor == path);
            if let Some(prior) = census.insert(folded, entry.clone()) {
                ensure!(
                    prior == entry,
                    "case-colliding or file/directory-conflicting standalone CFE source path"
                );
            }
        }
    }
    Ok(())
}

/// The caller has already bound the complete CFE logical manifest and every
/// payload digest. This is a separate typed authority for the standalone
/// path census. No unclassified family, nested/borrowed metadata or body
/// can reach the filesystem writer on this route.
pub fn standalone_local_cfe_paths(
    rows: &BTreeMap<String, Vec<u8>>,
    root_identity: Uuid,
    storage_format: u32,
    validate_component: impl Fn(&str) -> Result<()>,
) -> Result<BTreeSet<PathBuf>> {
    crate::mssql_dump::config_check::require_verified_source_environment()?;
    let root_name = root_identity.hyphenated().to_string();
    let packed = rows
        .get(&root_name)
        .context("missing CFE Configuration descriptor")?;
    validate_cfe_root_descriptor(packed, &root_name)?;
    let normalized = normalize_row(packed)?.context("missing CFE root adoption envelope")?;
    ensure!(
        normalized.adopted.len() == 1,
        "unclassified CFE root adoption graph"
    );
    let root = parse_row_strict(&inflate_complete_row(&normalized.packed)?)?;
    let facts =
        configuration_service_facts(&root).context("unclassified standalone CFE root graph")?;
    ensure!(
        facts.uuid == root_name,
        "CFE root descriptor identity differs from manifest"
    );
    ensure!(
        facts.compatibility == storage_format
            && normalized.adopted[0].uuid == facts.module_group_uuid,
        "CFE root compatibility or adoption identity differs from its manifest and graph"
    );
    validate_component(&facts.name)?;
    let mut owners = BTreeMap::new();
    let mut rows_expected = BTreeSet::from(["configinfo".to_owned(), root_name.clone()]);
    let mut paths = BTreeSet::from([PathBuf::from("Configuration.xml")]);
    let mut folded = BTreeSet::new();
    for (kind, ids) in facts.children {
        let admitted_family = kind == LANGUAGE_KIND || kind == COMMON_MODULE_KIND;
        ensure!(
            ids.is_empty() || admitted_family,
            "standalone CFE has an unmeasured metadata family or borrowed context: {kind}"
        );
        for id in ids {
            crate::cancel::check()?;
            ensure!(
                Uuid::parse_str(&id).is_ok_and(|uuid| !uuid.is_nil() && uuid.to_string() == id)
                    && rows_expected.insert(id.clone()),
                "ambiguous or invalid standalone CFE descriptor identity"
            );
            let blob = rows
                .get(&id)
                .context("missing declared standalone CFE descriptor")?;
            let plain = String::from_utf8(inflate_complete_row(blob)?)?;
            parse_row_strict(plain.as_bytes())?;
            let normalized = normalize_descriptor(plain.trim_start_matches('\u{feff}'))?;
            // The retained ordinary Language may record its own explicit
            // base mapping. A borrowed module or nested adopted descriptor
            // needs some other context and is not this measured cohort.
            ensure!(
                normalized.adopted.is_empty()
                    || (kind == LANGUAGE_KIND
                        && normalized.adopted.len() == 1
                        && normalized.adopted[0].uuid == id
                        && normalized.adopted[0].added_values.is_empty()),
                "standalone CFE has unmeasured borrowed descriptor context"
            );
            let tree = parse_row_strict(normalized.text.as_bytes())?;
            let typed = object_names(&kind, &tree)?;
            let reader = metadata_text_row_from_blob(&id, blob)
                .context("unclassified standalone CFE descriptor")?;
            let header = reader
                .header
                .context("standalone CFE descriptor has no name")?;
            let folder = reader
                .folder
                .context("standalone CFE descriptor has no source family")?;
            ensure!(
                reader.kind.as_deref() == Some(kind.as_str())
                    && typed.uuid == id
                    && typed.full_name == format!("{kind}.{}", header.name)
                    && typed.children.is_empty()
                    && typed.types.is_empty(),
                "standalone CFE declared descriptor disagrees with its typed source identity"
            );
            validate_component(&header.name)?;
            ensure!(
                folded.insert((kind.clone(), header.name.to_lowercase())),
                "case-colliding standalone CFE metadata paths"
            );
            let path = PathBuf::from(folder).join(format!("{}.xml", header.name));
            ensure!(
                paths.insert(path.clone()) && owners.insert(id, (kind.clone(), path)).is_none(),
                "duplicate standalone CFE metadata path"
            );
        }
    }
    for (name, blob) in rows {
        crate::cancel::check()?;
        if rows_expected.contains(name) {
            continue;
        }
        let (owner, suffix) = name
            .split_once('.')
            .context("standalone CFE has an unclassified descriptor")?;
        let (kind, xml) = owners
            .get(owner)
            .context("standalone CFE has an unclassified body owner")?;
        ensure!(
            kind == COMMON_MODULE_KIND
                && SourceAssetRegistry
                    .route_by_suffix(kind, suffix)
                    .is_some_and(|route| route.codec() == SourceAssetCodec::Module),
            "standalone CFE has an unclassified body role"
        );
        ibcmd_config_apply::restructure::bootstrap::validate_module_payload(blob)?;
        if ibcmd_module_blob::unpack_plain_text_module_body(blob).is_none() {
            ibcmd_module_blob::unpack_module_blob_text(blob)?;
        }
        let path = SourceAssetRegistry
            .source_path_by_suffix(xml, kind, suffix)
            .context("missing standalone CFE module path")?;
        ensure!(
            paths.insert(path) && rows_expected.insert(name.clone()),
            "ambiguous standalone CFE body path"
        );
    }
    ensure!(
        rows_expected.iter().eq(rows.keys()),
        "incomplete standalone CFE logical graph"
    );
    require_portable_paths(&paths, &validate_component)?;
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_path_census_refuses_duplicate_directory_file_roles() {
        let paths = |names: &[&str]| {
            names
                .iter()
                .copied()
                .map(PathBuf::from)
                .collect::<BTreeSet<_>>()
        };
        let component = |_: &str| Ok(());
        assert!(
            require_portable_paths(
                &paths(&[
                    "CommonModules/Example.xml",
                    "CommonModules/Example/Ext/Module.bsl"
                ]),
                &component
            )
            .is_ok()
        );
        assert!(
            require_portable_paths(
                &paths(&[
                    "CommonModules/Example.xml",
                    "CommonModules/Example.xml/Ext/Module.bsl"
                ]),
                &component
            )
            .is_err()
        );
        assert!(
            require_portable_paths(
                &paths(&["CommonModules/Example.xml", "commonmodules/example.xml"]),
                &component
            )
            .is_err()
        );
    }
}
