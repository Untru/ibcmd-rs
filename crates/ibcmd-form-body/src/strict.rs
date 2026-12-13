//! Admission for unchanged initial form bundles. This is separate from the
//! tolerant exporter reader: every envelope role is accounted for, while the
//! original body remains untouched. Typed root/section readers own the layout.

mod controls;

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use ibcmd_1c_text::{scan_1c_braced_value, split_1c_braced_fields};
use ibcmd_form_schema::{
    FormBodyEnvelopeSchema, FormBodyFieldRole, FormBodyRootKind, FormRootMemberKind,
    FormRootPrefixSchema, form_body_initial_footer, form_body_section_records,
    form_root_trailer_optional_blocks,
};

use crate::{form_body, record_text::parse_1c_quoted_string};

pub(crate) fn fields(text: &str) -> Result<Vec<&str>> {
    let text = text.trim();
    ensure!(
        scan_1c_braced_value(text, 0) == Some(text.len()),
        "form record framing is incomplete"
    );
    split_1c_braced_fields(text, 0).context("form record fields are malformed")
}

pub(crate) fn validate(plain: &str, type_refs: &BTreeMap<String, String>) -> Result<()> {
    let plain = plain.trim_start_matches('\u{feff}').trim();
    let envelope = fields(plain)?;
    let body = crate::blob::parse_declared_form_body(plain)?;
    let schema = FormBodyEnvelopeSchema::from_raw(body.revision.declared_marker(), envelope.len())
        .context("unknown or incomplete managed-form envelope")?;
    let root = fields(&body.layout)?;
    let kind = schema
        .root_kind(root.first().context("form has no root revision")?)
        .context("unknown managed-form root revision")?;
    let converted;
    let layout = match kind {
        FormBodyRootKind::Classic => body.layout.as_str(),
        FormBodyRootKind::Modern => {
            form_body::validate_modern_root_records(&body.layout)?;
            converted = crate::layout_8_5_1::down_convert_form_body_8_5_1(&body)?.0;
            converted.layout.as_str()
        }
    };
    validate_root_framing(layout, schema.allows_local_control_ids())?;
    for (role, field) in schema.roles().iter().copied().zip(envelope) {
        use FormBodyFieldRole::*;
        match role {
            Revision | Layout => {}
            Module => {
                parse_1c_quoted_string(field).context("form module is not a quoted string")?;
            }
            AdoptionFlag | BaseForm => ensure!(
                form_body_initial_footer(role, field),
                "initial managed-form footer is not supported"
            ),
            Attributes | Parameters | Commands | NavigationPanel | CommandBar => {
                let entries = fields(field)?;
                let span = form_body_section_records(role, &entries)
                    .context("form section has an unknown header or count")?;
                for record in &entries[span] {
                    let members = fields(record)?;
                    let valid = match role {
                        Attributes => validate_attribute(&members, type_refs)?,
                        Parameters => ibcmd_form_schema::initial_form_parameter(&members)
                            .is_some_and(|(name, pattern)| {
                                valid_name_and_type(name, pattern, type_refs)
                            }),
                        Commands => {
                            form_body::parse_initial_form_command(record, type_refs).is_some()
                        }
                        NavigationPanel | CommandBar => {
                            form_body::form_command_interface_item_schema(record).is_some()
                        }
                        _ => unreachable!("section role"),
                    };
                    ensure!(valid, "form section carries an unknown record");
                }
                if role == Attributes {
                    crate::scan_form_attributes_tail_layout(field)?;
                }
            }
        }
    }
    Ok(())
}

fn valid_name_and_type(name: &str, pattern: &str, type_refs: &BTreeMap<String, String>) -> bool {
    parse_1c_quoted_string(name).is_ok_and(|name| !name.trim().is_empty())
        && fields(pattern).is_ok()
        && form_body::parse_form_type_pattern(pattern, type_refs, false).is_some()
}

fn validate_attribute(members: &[&str], type_refs: &BTreeMap<String, String>) -> Result<bool> {
    let Some(attribute) = ibcmd_form_schema::InitialFormAttribute::from_raw(members) else {
        return Ok(false);
    };
    let identity = fields(attribute.identity)?;
    if !matches!(identity.as_slice(), [id] if is_integer(id.trim()))
        || !valid_name_and_type(attribute.name, attribute.pattern, type_refs)
        || form_body::parse_form_localized_strings_complete(attribute.title).is_none()
        || attribute.rights.iter().any(|field| {
            fields(field).is_err()
                || form_body::form_command_interface_visibility_schema(field).is_none()
        })
    {
        return Ok(false);
    }
    for record in attribute.records {
        fields(record)?;
    }
    for column in attribute.columns {
        let column = fields(column)?;
        if ibcmd_form_schema::FormAttributeColumnSchema::from_raw_layout(&column).is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(crate) fn root_prefix_schema(root: &[&str]) -> Option<FormRootPrefixSchema> {
    FormRootPrefixSchema::from_raw_layout(root, |slot| {
        let Some(value) = root.get(slot).map(|value| value.trim()) else {
            return FormRootMemberKind::Other;
        };
        if value.starts_with('{') && fields(value).is_ok() {
            FormRootMemberKind::Record
        } else if uuid::Uuid::parse_str(value).is_ok() {
            FormRootMemberKind::Uuid
        } else if is_integer(value) {
            FormRootMemberKind::Integer
        } else {
            FormRootMemberKind::Other
        }
    })
}

/// Complete root framing, separate from the exporter's tolerant suffix search.
pub(crate) fn validate_root_framing(layout: &str, source_controls: bool) -> Result<()> {
    let root = fields(layout).context("native root complete framing")?;
    let prefix = root_prefix_schema(&root)
        .context("managed-form root has an incomplete or unknown required prefix/child list")?;
    let trailer = root
        .get(prefix.trailer_start()..)
        .context("managed-form root has no complete trailer")?;
    ensure!(
        form_root_trailer_optional_blocks(root.first().copied(), trailer).is_some(),
        "managed-form root has an unknown child/trailer layout"
    );
    let navigators = form_body::validate_required_root_records(&root, &prefix, source_controls)?;
    controls::validate(&root, &prefix, source_controls, &navigators)?;
    Ok(())
}

pub(crate) fn is_integer(value: &str) -> bool {
    let digits = value.strip_prefix('-').unwrap_or(value);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}
