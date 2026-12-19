//! Cache values of a verified native CommonCommand descriptor.

use anyhow::{Context, Result, ensure};
use ibcmd_format_schema::{ObjectKind, ProfileId};
use ibcmd_ir::ir::{IrObject, PictureIr};
use ibcmd_ir::si_project::project_common_command_si;
use ibcmd_metadata_model::metadata_model::{
    ContextResolver, DescriptorContext,
    common::{Header, Localized, crlf_strings, localized_brace},
    decode_metadata_element, projection,
};
use ibcmd_restructure::brace::Brace;
use ibcmd_restructure::service_cache::command_service_cache as layout;
use std::path::Path;

use super::command_groups::typed;
use crate::restructure::caches::help_props::Entry;

/// Command facts used by the service-cache bootstrap. They are projected from
/// the shared schema-driven IR object, not re-parsed here.
pub(super) struct CommandFacts {
    pub header: Header,
    /// Resolved command-group UUID.
    pub group: String,
    pub tooltip: Localized,
    pub picture: PictureIr,
    /// `{0,<key>,<modifiers>}`, `{0,0,0}` when none.
    pub shortcut: Brace,
    pub representation: i64,
    pub parameter_type: Brace,
    pub parameter_use_mode: i64,
    pub modifies_data: bool,
    pub include_help_in_contents: bool,
}

pub(super) fn decode(
    xml: &[u8],
    _path: &Path,
    context: &DescriptorContext,
) -> Result<CommandFacts> {
    let doc = ibcmd_metadata_model::metadata_model::xml::MetadataXml::parse(xml)?;
    decode_element(
        doc.object()?,
        layout::COMMON_COMMAND_KIND,
        Path::new(""),
        context,
    )
}

pub(super) fn decode_element(
    element: &ibcmd_metadata_model::metadata_model::xml::Element,
    kind: &str,
    _path: &Path,
    context: &DescriptorContext,
) -> Result<CommandFacts> {
    ensure!(element.name == kind, "command descriptor kind mismatch");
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
            super::wire_uuid(identity).context("invalid command parameter type UUID")?;
        }
    }
    let object = decode_metadata_element(element, ObjectKind::CommonCommand, context)?;
    command_facts(&object, context)
}

fn command_facts(object: &IrObject, context: &DescriptorContext) -> Result<CommandFacts> {
    let profile = ProfileId::from_xml_version(&context.version)
        .context("unsupported metadata XML version for command projection")?;
    let resolver = ContextResolver(context);
    let si = project_common_command_si(object, profile, &resolver)?;
    super::wire_uuid(&si.group).context("invalid command group UUID")?;
    let picture = projection::resolve_picture_for_storage(&si.picture, context)?;
    Ok(CommandFacts {
        header: projection::header(object),
        group: si.group,
        tooltip: si.tooltip,
        picture,
        shortcut: si.shortcut,
        representation: si.representation,
        parameter_type: si.parameter_type,
        parameter_use_mode: si.parameter_use_mode,
        modifies_data: si.modifies_data,
        include_help_in_contents: si.include_help_in_contents,
    })
}

fn numeric(id: &str, value: i64) -> (String, Brace) {
    (
        id.to_owned(),
        Brace::List(vec![Brace::str("N"), Brace::num(value)]),
    )
}

pub(super) fn properties(command: &CommandFacts) -> Result<Entry> {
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
    if !command.picture.is_empty() {
        let picture = ibcmd_ir::picture_codec::encode_brace(
            &command.picture,
            &ibcmd_ir::ir::MapResolver::default(),
            "common command picture",
        )?;
        props.push(typed(layout::COMMAND_PICTURE, picture));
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
