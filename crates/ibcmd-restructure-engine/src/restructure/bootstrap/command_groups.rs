//! Shared native command property map and typed initial command-group facts.

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, ObjectXml,
    common::{CommandGroup, CommonCommand, Picture, PictureSource, crlf_strings, localized_brace},
    xml::MetadataXml,
};
use ibcmd_restructure::{
    brace::Brace,
    service_cache::{CACHE_E05C0074, command_service_cache as layout},
};
use std::{collections::BTreeMap, path::Path};

use crate::restructure::caches::{
    help_props::{Entry, HelpProps},
    order::iteration_order,
};

/// Called only after the complete descriptor was recompiled and matched in
/// the closed staged source context.
pub(super) fn decode(xml: &[u8], path: &Path, context: &DescriptorContext) -> Result<CommandGroup> {
    let doc = MetadataXml::parse(xml)?;
    let element = doc.object()?;
    let props = element
        .child("Properties")
        .context("command group properties")?;
    let group = CommandGroup::from_xml(
        &ObjectXml {
            element,
            kind: layout::COMMAND_GROUP_KIND,
            uuid: element
                .attr("uuid")
                .context("command group identity")?
                .to_owned(),
            name: props
                .child_text("Name")
                .context("command group name")?
                .to_owned(),
            path,
        },
        context,
    )?;
    ensure!(
        !ibcmd_metadata_model::metadata_model::common::is_native_command_group_identity(
            &group.header.uuid
        ),
        "command group aliases a native command group"
    );
    validate_picture_identity(&group.picture)?;
    Ok(group)
}

/// Native stores an explicit missing-picture UUID without a metadata owner;
/// independently measured opaque picture controls retain that typed wire
/// value. Validate identity spelling rather than refusing a legitimate loss.
pub(super) fn validate_picture_identity(picture: &Picture) -> Result<()> {
    if let PictureSource::Uuid(id) = &picture.source {
        super::wire_uuid(id).context("invalid picture UUID")?;
    }
    Ok(())
}

pub(super) fn typed(property: layout::TypedProperty, value: Brace) -> (String, Brace) {
    (
        property.id.to_owned(),
        Brace::List(vec![Brace::str("#"), Brace::atom(property.class), value]),
    )
}

pub(super) fn add(
    service: &mut BTreeMap<&'static str, Vec<u8>>,
    groups: &[CommandGroup],
    commands: &[CommonCommand],
    owned_commands: &[&CommonCommand],
) -> Result<Vec<Entry>> {
    if groups.is_empty() && commands.is_empty() && owned_commands.is_empty() {
        return Ok(Vec::new());
    }
    let mut group_help = Vec::new();
    let mut entries = Vec::new();
    let count = commands
        .len()
        .checked_add(groups.len())
        .and_then(|count| count.checked_add(owned_commands.len()))
        .context("command property count overflow")?;
    i64::try_from(count).context("command property count not representable")?;
    entries.try_reserve_exact(count)?;
    // Native inserts the complete command collection before group owners;
    // it does not follow the two classes' registry order.
    for command in commands {
        entries.push(super::common_commands::properties(command)?);
    }
    for group in groups {
        let key = &group.header.uuid;
        group_help.push(Entry {
            key: key.clone(),
            props: vec![
                typed(layout::CATEGORY, Brace::num(group.category)),
                typed(layout::PICTURE, group.picture.to_brace()),
                typed(layout::REPRESENTATION, Brace::num(group.representation)),
            ],
        });
        let mut tooltip = localized_brace(&group.tooltip);
        crlf_strings(&mut tooltip);
        entries.push(Entry {
            key: key.clone(),
            props: vec![typed(layout::TOOLTIP, tooltip)],
        });
    }

    // Commands owned by registers follow groups in the native insertion
    // sequence. Equal hash buckets expose any accidental phase reordering.
    for command in owned_commands {
        entries.push(super::common_commands::properties(command)?);
    }

    // The native command-properties row is a flat keyed property map in the
    // same measured UUID hash iteration order as the other service maps.
    let order = iteration_order(entries.iter().map(|entry| entry.key.as_str()))?
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut by_key = BTreeMap::new();
    for entry in entries {
        ensure!(
            by_key.insert(entry.key.clone(), entry).is_none(),
            "duplicate command property owner"
        );
    }
    let entries = order
        .into_iter()
        .map(|key| {
            by_key
                .remove(&key)
                .context("command cache order has no owner")
        })
        .collect::<Result<Vec<_>>>()?;
    service.insert(CACHE_E05C0074, HelpProps { entries }.render());
    Ok(group_help)
}
