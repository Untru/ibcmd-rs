//! Command helpers still shared by non-DB descriptors.

use anyhow::{Result, anyhow, bail};

use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::values::{
    bool_text, code_text, header, header_elements, localized_element, reference_name, type_element,
};
use crate::metadata_model::export::{
    Build, ExportContext, atom, el, item, leaf, list, number, short,
};
use crate::metadata_model::xml::Element;

fn builtin_command_group(uuid: &str) -> Option<&'static str> {
    ibcmd_format_schema::form_commands::COMMON_COMMAND_GROUPS
        .iter()
        .find_map(|(id, name)| (*id == uuid).then_some(*name))
}

/// `{4,<present>,<value>,"",<x>,<y>,<load transparent>,0,""}` -> `<Picture>`
/// through the shared picture codec.
fn picture(node: &Brace, context: &ExportContext) -> Result<Element> {
    let picture = crate::metadata_model::projection::picture_from_brace(node, &context.names)?;
    Ok(crate::metadata_model::projection::picture_to_xml(&picture))
}

/// `{0,<key>,<modifiers>}` -> `Ctrl+Alt+Shift+Key`; empty for `{0,0,0}`.
pub(crate) fn shortcut(node: &Brace) -> Result<String> {
    let fields = list(node)?;
    let code = number(item(fields, 1)?)?;
    let mask = number(item(fields, 2)?)?;
    if code == 0 {
        return Ok(String::new());
    }
    let key_code = u16::try_from(code).map_err(|_| anyhow!("unknown shortcut key {code}"))?;
    let mask_bits = u16::try_from(mask).unwrap_or(0);
    ibcmd_format_schema::form::format_shortcut_tuple(
        key_code,
        mask_bits,
        ibcmd_format_schema::form::ShortcutKeySet::Extended,
    )
    .ok_or_else(|| anyhow!("unknown shortcut key {code}"))
}

/// `{1,{2,<uuid>,<command value>},{9,...}}` -> `<Command>`.
pub(crate) fn command(body: &Brace, context: &ExportContext) -> Result<Element> {
    let names = &context.names;
    let fields = list(body)?;
    let identity = list(item(fields, 1)?)?;
    let uuid = atom(item(identity, 1)?)?;
    let record = list(item(fields, 2)?)?;
    if atom(item(record, 0)?)? != "9" {
        bail!("not a command record: {}", short(item(fields, 2)?));
    }
    let head = header(item(record, 9)?)?;
    let [name, synonym, comment] = header_elements(&head)?;
    let group_uuid = atom(item(list(item(record, 7)?)?, 1)?)?;
    let group = match builtin_command_group(group_uuid) {
        Some(group) => group.to_string(),
        None => reference_name(group_uuid, names)?,
    };
    let properties = el("Properties")
        .child(name)
        .child(synonym)
        .child(comment)
        .child(leaf("Group", group))
        .child(type_element(
            "CommandParameterType",
            item(record, 8)?,
            names,
        )?)
        .child(leaf(
            "ParameterUseMode",
            code_text(item(record, 11)?, &[("Single", 0), ("Multiple", 1)])?,
        ))
        .child(leaf("ModifiesData", bool_text(item(record, 10)?)?))
        .child(leaf(
            "Representation",
            code_text(
                item(record, 2)?,
                &[
                    ("Text", 0),
                    ("Picture", 1),
                    ("PictureAndText", 2),
                    ("Auto", 3),
                ],
            )?,
        ))
        .child(localized_element("ToolTip", item(record, 3)?)?)
        .child(picture(item(record, 1)?, context)?)
        .child(leaf("Shortcut", shortcut(item(record, 5)?)?))
        .child(leaf(
            "OnMainServerUnavalableBehavior",
            code_text(item(record, 12)?, &[("Auto", 0)])?,
        ));
    Ok(el("Command").attr("uuid", uuid).child(properties))
}
