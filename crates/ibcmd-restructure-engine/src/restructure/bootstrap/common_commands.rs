//! Cache values of a verified native CommonCommand descriptor.

use anyhow::{Context, Result, ensure};
use ibcmd_metadata_model::metadata_model::{
    DescriptorContext, ObjectXml,
    common::{CommonCommand, PictureSource, crlf_strings, localized_brace},
    xml::{Element, MetadataXml},
};
use ibcmd_restructure::{brace::Brace, service_cache::command_service_cache as layout};
use std::path::Path;

use super::command_groups::{typed, validate_picture_identity};
use crate::restructure::caches::help_props::Entry;

pub(super) fn decode(
    xml: &[u8],
    path: &Path,
    context: &DescriptorContext,
) -> Result<CommonCommand> {
    let doc = MetadataXml::parse(xml)?;
    let element = doc.object()?;
    decode_element(element, layout::COMMON_COMMAND_KIND, path, context)
}

/// Shared verification of root and owner-inline command properties.
pub(super) fn decode_element(
    element: &Element,
    kind: &str,
    path: &Path,
    context: &DescriptorContext,
) -> Result<CommonCommand> {
    let props = element
        .child("Properties")
        .context("common command properties")?;
    // Native import refuses an unknown command category even when explicitly
    // spelled as a UUID. The verified closed exporter emits an opaque fallback
    // only if neither a native group nor a declared owner can resolve it.
    ensure!(
        props.child_text("Group").is_some_and(|reference| !reference
            .trim()
            .starts_with(layout::EXPLICIT_UUID_REFERENCE_PREFIX)),
        "common command group is not a declared owner or native group"
    );
    // Unlike a named, missing dependency, native accepts an explicitly
    // opaque UUID in CommandParameterType and retains it in its cache. That
    // measured wire value still has to have a valid UUID spelling.
    if let Some(parameter) = props.child("CommandParameterType") {
        for child in parameter.children_named("TypeId") {
            let identity = child.text.trim();
            ensure!(
                crate::text::is_uuid_text(identity),
                "invalid command parameter type identity spelling"
            );
            uuid::Uuid::parse_str(identity).context("invalid command parameter type UUID")?;
        }
    }
    let command = CommonCommand::from_xml(
        &ObjectXml {
            element,
            kind,
            uuid: element
                .attr("uuid")
                .context("common command identity")?
                .to_owned(),
            name: props
                .child_text("Name")
                .context("common command name")?
                .to_owned(),
            path,
        },
        context,
    )?;
    ensure!(
        crate::text::is_uuid_text(&command.group),
        "invalid command group identity spelling"
    );
    uuid::Uuid::parse_str(&command.group).context("invalid command group UUID")?;
    validate_picture_identity(&command.picture)?;
    Ok(command)
}

fn numeric(id: &str, value: i64) -> (String, Brace) {
    (
        id.to_owned(),
        Brace::List(vec![Brace::str("N"), Brace::num(value)]),
    )
}

pub(super) fn properties(command: &CommonCommand) -> Result<Entry> {
    let mut props = Vec::new();
    props.push(typed(
        layout::COMMAND_IDENTITY,
        Brace::List(vec![
            Brace::num(2),
            Brace::atom(&command.header.uuid),
            Brace::atom(layout::COMMON_COMMAND_CLASS),
        ]),
    ));
    if !command.tooltip.is_empty() {
        props.push(typed(layout::TOOLTIP, localized_brace(&command.tooltip)));
    }
    let empty_shortcut = Brace::List(vec![Brace::num(0), Brace::num(0), Brace::num(0)]);
    if command.shortcut != empty_shortcut {
        props.push((
            layout::COMMAND_SHORTCUT.id.to_owned(),
            Brace::List(vec![
                Brace::str("#"),
                Brace::atom(layout::COMMAND_SHORTCUT.class),
                Brace::num(1),
                command.shortcut.clone(),
            ]),
        ));
    }
    if command.picture.source != PictureSource::None {
        props.push(typed(layout::COMMAND_PICTURE, command.picture.to_brace()));
    }
    if command.representation != layout::DEFAULT_REPRESENTATION {
        props.push(numeric(
            layout::COMMAND_REPRESENTATION_ID,
            command.representation,
        ));
    }
    let Some([marker, parts @ ..]) = command.parameter_type.as_list() else {
        anyhow::bail!("common command has no parameter pattern")
    };
    ensure!(
        marker.as_str() == Some("Pattern"),
        "invalid common command parameter pattern"
    );
    if !parts.is_empty() {
        props.push(typed(
            layout::COMMAND_PARAMETER_TYPE,
            command.parameter_type.clone(),
        ));
    }
    if command.parameter_use_mode != layout::DEFAULT_PARAMETER_USE_MODE {
        props.push(numeric(
            layout::COMMAND_PARAMETER_USE_ID,
            command.parameter_use_mode,
        ));
    }
    if command.modifies_data {
        props.push((
            layout::COMMAND_MODIFIES_DATA_ID.to_owned(),
            Brace::List(vec![Brace::str("B"), Brace::num(1)]),
        ));
    }
    props.push(typed(
        layout::COMMAND_GROUP,
        Brace::List(vec![Brace::num(1), Brace::atom(&command.group)]),
    ));
    for (_, value) in &mut props {
        crlf_strings(value);
    }
    Ok(Entry {
        key: command.header.uuid.clone(),
        props,
    })
}
