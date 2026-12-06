//! Bind the exact measured Role source projection to the stage's source census.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_blob::{
    role_rights_writer::{
        SourceTreeRoleRightsSource, role_source_matches_export, role_verification_targets,
    },
    xml::MetadataXml,
};

use super::{TreeComparer, sha256_hex};

/// None is an unrelated route or an unmeasured XML envelope, not a waiver of
/// its existing comparison. Some(Err) is a measured Role refusal, including
/// an identical but noncanonical body. The actual export is never normalized.
pub(super) fn compare(
    comparer: &TreeComparer,
    relative: &str,
    actual: &[u8],
    source: &[u8],
    bound_source: bool,
) -> Option<Result<()>> {
    let parts = relative.split('/').collect::<Vec<_>>();
    let ["Roles", owner, "Ext", "Rights.xml"] = parts.as_slice() else {
        return None;
    };
    if owner.is_empty() {
        return None;
    }
    let targets = role_verification_targets(source)?;
    if targets.is_empty() && actual == source {
        return Some(Ok(()));
    }
    if !bound_source {
        return Some(Err(anyhow::anyhow!(
            "source Rights.xml has no hash-bound census"
        )));
    }
    Some((|| {
        let context = bound_context(comparer, owner, &targets)?;
        ensure!(
            role_source_matches_export(source, actual, &context),
            "typed Rights.xml readback differs from the expected native source projection"
        );
        Ok(())
    })())
}

fn capture(comparer: &TreeComparer, relative: &str) -> Result<(PathBuf, Arc<Vec<u8>>)> {
    let known = comparer
        .tree()?
        .get(relative)
        .and_then(|file| file.sha256.as_ref())
        .with_context(|| format!("unbound Role metadata input {relative}"))?;
    let path = comparer.tree_root.join(relative);
    let bytes =
        fs::read(&path).with_context(|| format!("cannot read Role metadata input {relative}"))?;
    ensure!(
        sha256_hex(&bytes) == *known,
        "Role metadata source changed: {relative}"
    );
    Ok((path, Arc::new(bytes)))
}

fn bound_context(
    comparer: &TreeComparer,
    owner: &str,
    targets: &BTreeSet<(String, String)>,
) -> Result<SourceTreeRoleRightsSource> {
    let (root_path, root_bytes) = capture(comparer, "Configuration.xml")?;
    let root = MetadataXml::parse(&root_bytes).context("parse captured Configuration.xml")?;
    let object = root.object()?;
    ensure!(
        object.name == "Configuration"
            && uuid::Uuid::parse_str(object.attr("uuid").context("Configuration has no uuid")?)
                .is_ok(),
        "not a captured Configuration descriptor"
    );
    let children = object
        .child("ChildObjects")
        .context("Configuration has no declared children")?;
    let mut descriptors = vec![("Role", owner, format!("Roles/{owner}.xml"))];
    for (kind, name) in targets {
        if kind == "Configuration" {
            ensure!(
                object
                    .child("Properties")
                    .and_then(|p| p.child_text("Name"))
                    == Some(name.as_str()),
                "Role readback target is not the captured Configuration root"
            );
            continue;
        }
        let folder = crate::mssql_dump::root_family_folder(kind)
            .with_context(|| format!("unbound Role target family {kind}"))?;
        descriptors.push((kind.as_str(), name.as_str(), format!("{folder}/{name}.xml")));
    }
    let mut files = HashMap::from([(root_path, root_bytes)]);
    for (kind, name, relative) in &descriptors {
        // Never follow a name outside its actual captured root membership.
        ensure!(
            matches!(Path::new(name).components().collect::<Vec<_>>().as_slice(), [std::path::Component::Normal(part)] if *part == std::ffi::OsStr::new(name))
                && !name.contains(['/', '\\', ':'])
                && children
                    .children_named(kind)
                    .filter(|child| child.text.trim() == *name)
                    .count()
                    == 1,
            "Role metadata input {kind}.{name} is not a unique root member"
        );
        let (path, bytes) = capture(comparer, relative)?;
        // Role is the body owner, not a target supported by the existing
        // rights-target resolver. Bind its actual descriptor independently.
        let descriptor = MetadataXml::parse(&bytes)?;
        let node = descriptor.object()?;
        ensure!(
            node.name == *kind
                && node.child("Properties").and_then(|p| p.child_text("Name")) == Some(*name),
            "captured descriptor has a different owner: {kind}.{name}"
        );
        ensure!(
            !uuid::Uuid::parse_str(node.attr("uuid").context("descriptor has no uuid")?)?.is_nil(),
            "nil captured metadata identity"
        );
        files.insert(path, bytes);
    }
    let context =
        SourceTreeRoleRightsSource::from_closed_files(comparer.tree_root.clone(), Arc::new(files));
    Ok(context)
}
