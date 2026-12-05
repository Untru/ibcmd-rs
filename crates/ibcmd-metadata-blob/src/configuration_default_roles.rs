//! Replace the two coherent native default-Role properties in a main
//! Configuration descriptor. The caller validates the measured tuple layout.

use std::collections::HashSet;

use anyhow::{Context, Result, ensure};
use ibcmd_restructure::brace::Brace;
use ibcmd_schema::configuration_root::ConfigurationDefaultRolesLayout as Layout;
use uuid::Uuid;

use crate::{MetadataSourceContext, parse_simple_metadata_xml_properties, xml::Element};

fn native_uuid(node: &Brace) -> Result<Uuid> {
    Uuid::parse_str(
        node.as_atom()
            .context("default Role identity is not an atom")?,
    )
    .context("invalid default Role identity")
}

fn validate_preimage(fields: &[Brace]) -> Result<()> {
    let first = native_uuid(
        fields
            .get(Layout::FIRST_ROLE)
            .context("missing first default Role identity")?,
    )?;
    let entries = fields
        .get(Layout::REFERENCES)
        .and_then(Brace::as_list)
        .context("missing default Role list")?;
    let [tag, count, refs @ ..] = entries else {
        anyhow::bail!("malformed default Role list header");
    };
    ensure!(
        tag.as_atom() == Some(Layout::LIST_TAG)
            && count.as_atom() == Some(refs.len().to_string().as_str()),
        "default Role list count or tag is invalid"
    );
    let mut seen = HashSet::new();
    seen.try_reserve(refs.len())
        .context("allocate default Role preimage identities")?;
    let mut first_ref = None;
    for entry in refs {
        let Some([marker, class, target]) = entry.as_list() else {
            anyhow::bail!("malformed default Role reference");
        };
        ensure!(
            marker.as_str() == Some(Layout::REFERENCE_MARKER)
                && class.as_atom() == Some(Layout::REFERENCE_CLASS_ID),
            "default Role reference has an unrecognized class"
        );
        let Some([tag, id]) = target.as_list() else {
            anyhow::bail!("malformed default Role target");
        };
        ensure!(
            tag.as_atom() == Some(Layout::TARGET_TAG),
            "default Role target has an invalid tag"
        );
        let id = native_uuid(id)?;
        ensure!(
            !id.is_nil() && seen.insert(id),
            "invalid or duplicated stored default Role identity"
        );
        first_ref.get_or_insert(id);
    }
    ensure!(
        first == first_ref.unwrap_or(Uuid::nil()),
        "default Role list and first identity disagree"
    );
    Ok(())
}

pub(super) fn patch(
    fields: &mut [Brace],
    root: &Element,
    roles: &Element,
    source: &MetadataSourceContext,
) -> Result<()> {
    validate_preimage(fields)?;
    ensure!(
        roles.text.trim().is_empty(),
        "DefaultRoles contains unexpected text"
    );
    let children = root
        .child("ChildObjects")
        .context("Configuration has no declared children")?;
    let mut declared = HashSet::new();
    declared
        .try_reserve(children.children.len())
        .context("allocate declared Role names")?;
    for role in children.children_named(Layout::KIND) {
        ensure!(
            role.children.is_empty()
                && !role.text.trim().is_empty()
                && declared.insert(role.text.trim()),
            "Configuration has invalid or duplicated Role membership"
        );
    }
    let mut seen = HashSet::new();
    seen.try_reserve(roles.children.len())
        .context("allocate default Role identities")?;
    let mut refs = Vec::new();
    refs.try_reserve_exact(
        roles
            .children
            .len()
            .checked_add(2)
            .context("default Role list length overflow")?,
    )
    .context("allocate default Role references")?;
    refs.push(Brace::atom(Layout::LIST_TAG));
    refs.push(Brace::num(
        i64::try_from(roles.children.len()).context("default Role count cannot be represented")?,
    ));
    let mut first = None;
    for item in &roles.children {
        ensure!(
            item.name == Layout::SOURCE_ITEM
                && item.children.is_empty()
                && item.attr("type") == Some(Layout::SOURCE_REFERENCE_TYPE),
            "invalid DefaultRoles source reference"
        );
        let name = item
            .text
            .trim()
            .strip_prefix(Layout::REFERENCE_PREFIX)
            .context("DefaultRoles target is not a Role")?;
        ensure!(
            ibcmd_1c_text::is_source_path_segment(name) && declared.contains(name),
            "default Role {name} is not a declared root member"
        );
        let path = source
            .source_root
            .join(Layout::FOLDER)
            .join(format!("{name}.xml"));
        let bytes = source
            .read_source(&path)
            .with_context(|| format!("read default Role descriptor {name}"))?;
        let descriptor = parse_simple_metadata_xml_properties(&bytes)?;
        ensure!(
            descriptor.kind == Layout::KIND && descriptor.name == name,
            "default Role descriptor has a different identity: {name}"
        );
        let id = Uuid::parse_str(&descriptor.uuid)?;
        ensure!(
            !id.is_nil() && seen.insert(id),
            "invalid or duplicated default Role target {name}"
        );
        first.get_or_insert(id);
        refs.push(Brace::list(vec![
            Brace::str(Layout::REFERENCE_MARKER),
            Brace::atom(Layout::REFERENCE_CLASS_ID),
            Brace::list(vec![Brace::atom(Layout::TARGET_TAG), Brace::atom(id)]),
        ]));
    }
    fields[Layout::FIRST_ROLE] = Brace::atom(first.unwrap_or(Uuid::nil()));
    fields[Layout::REFERENCES] = Brace::list(refs);
    Ok(())
}
