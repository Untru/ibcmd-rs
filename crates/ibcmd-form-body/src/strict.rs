//! Admission for unchanged initial form bundles. This is separate from the
//! tolerant exporter reader: every envelope role is accounted for, while the
//! original body remains untouched. Typed root/section readers own the layout.

mod controls;
pub use controls::source_checkbox_placeholder;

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

/// The shared projection validates the counted layout and typed values but
/// can stop at the closing brace of a valid prefix. Publication retains all
/// bytes, including each role override, so check those boundaries as well.
pub(crate) fn valid_rights(record: &str) -> bool {
    let Ok(envelope) = fields(record) else {
        return false;
    };
    let [_, scope] = envelope.as_slice() else {
        return false;
    };
    let Ok(scope) = fields(scope) else {
        return false;
    };
    let [_, common, _, overrides @ ..] = scope.as_slice() else {
        return false;
    };
    let mut remaining = overrides;
    while let [_, value, tail @ ..] = remaining {
        if fields(value).is_err() {
            return false;
        }
        remaining = tail;
    }
    remaining.is_empty()
        && fields(common).is_ok()
        && form_body::form_command_interface_visibility_schema(record).is_some()
}

pub(crate) fn validate(plain: &str, type_refs: &BTreeMap<String, String>) -> Result<()> {
    validate_body(plain, type_refs, false)
}

/// Container-assisted overlays check the declared frame here. The full
/// exporter checks the records with its descriptor and extension indexes.
pub fn validate_overlay_envelope(plain: &str) -> Result<()> {
    let plain = plain.trim_start_matches('\u{feff}').trim();
    let envelope = fields(plain)?;
    let body = crate::blob::parse_declared_form_body(plain)?;
    checked_root(&body, envelope.len()).map(drop)
}

fn checked_root(
    body: &crate::ParsedFormBodyBlob,
    count: usize,
) -> Result<(FormBodyEnvelopeSchema, FormBodyRootKind)> {
    let schema = FormBodyEnvelopeSchema::from_raw(body.revision.declared_marker(), count)
        .context("unknown or incomplete managed-form envelope")?;
    let root = fields(&body.layout)?;
    let kind = schema
        .root_kind(root.first().context("form has no root revision")?)
        .context("unknown managed-form root revision")?;
    Ok((schema, kind))
}

/// Admission for a standalone source row without an external type index.
pub fn validate_overlay_body(plain: &str) -> Result<()> {
    validate_body(plain, &BTreeMap::new(), true)
}

fn validate_body(plain: &str, type_refs: &BTreeMap<String, String>, overlay: bool) -> Result<()> {
    let plain = plain.trim_start_matches('\u{feff}').trim();
    let envelope = fields(plain)?;
    let body = crate::blob::parse_declared_form_body(plain)?;
    let (schema, kind) = checked_root(&body, envelope.len())?;
    let converted;
    let layout = match kind {
        FormBodyRootKind::Classic => body.layout.as_str(),
        FormBodyRootKind::Modern => {
            converted = crate::layout_8_5_1::initial_body(&body)?;
            converted.layout.as_str()
        }
    };
    let source_controls = schema.allows_local_control_ids();
    validate_framing(
        layout,
        source_controls,
        overlay
            && body.revision == crate::FormBodyRevision::V4
            && kind == FormBodyRootKind::Classic,
    )?;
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
                let has_extra_fields = span.end != entries.len();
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
                if role == Attributes
                    && let ibcmd_xml::DcsChildParseOutcome::Unsupported(reason) =
                        crate::attributes_tail::parse_attribute_storage(field, has_extra_fields)?
                {
                    anyhow::bail!("unsupported attributes storage document: {reason}");
                }
            }
        }
    }
    Ok(())
}

fn valid_name_and_type(name: &str, pattern: &str, type_refs: &BTreeMap<String, String>) -> bool {
    parse_1c_quoted_string(name).is_ok_and(|name| !name.trim().is_empty())
        && fields(pattern).is_ok_and(|parts| {
            parts.iter().skip(1).all(|member| {
                fields(member).is_ok_and(|parts| ibcmd_form_schema::initial_type_member(&parts))
            })
        })
        && form_body::parse_form_type_pattern(pattern, type_refs, false).is_some()
}

fn valid_attribute_paths(record: &str) -> Result<bool> {
    let list = fields(record)?;
    let Some(entries) = ibcmd_form_schema::initial_attribute_entries(&list) else {
        return Ok(false);
    };
    for entry in entries {
        let path = fields(entry)?;
        let Some(components) = ibcmd_form_schema::initial_attribute_path(&path) else {
            return Ok(false);
        };
        for component in components {
            let valid = match fields(component)?.as_slice() {
                [index] => index.trim().parse::<i64>().is_ok(),
                [index, id] => {
                    index.trim().parse::<i64>().is_ok() && uuid::Uuid::parse_str(id.trim()).is_ok()
                }
                _ => false,
            };
            if !valid {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn valid_attribute_settings(record: &str) -> Result<bool> {
    let settings = fields(record)?;
    let Some(entries) = ibcmd_form_schema::initial_attribute_settings(&settings) else {
        return Ok(false);
    };
    for pair in entries.chunks_exact(2) {
        let [key, value] = pair else {
            return Ok(false);
        };
        if !parse_1c_quoted_string(key).is_ok_and(|name| !name.trim().is_empty()) {
            return Ok(false);
        }
        fields(value)?;
    }
    Ok(true)
}

fn validate_attribute(members: &[&str], type_refs: &BTreeMap<String, String>) -> Result<bool> {
    let Some(attribute) = ibcmd_form_schema::InitialFormAttribute::from_raw(members) else {
        return Ok(false);
    };
    let valid = |name: &str, title: &str, pattern: &str, rights: [&str; 2], options: &str| {
        valid_name_and_type(name, pattern, type_refs)
            && form_body::parse_form_localized_strings_complete(title).is_some()
            && rights.iter().all(|field| valid_rights(field))
            && fields(options)
                .is_ok_and(|refs| form_body::form_reference_list_declared_members(&refs).is_some())
    };
    let identity = fields(attribute.identity)?;
    if !matches!(identity.as_slice(), [id] if id.trim().parse::<i64>().is_ok())
        || !valid(
            attribute.name,
            attribute.title,
            attribute.pattern,
            attribute.rights,
            attribute.options,
        )
        || !valid_attribute_settings(attribute.settings)?
    {
        return Ok(false);
    }
    for record in attribute.paths {
        if !valid_attribute_paths(record)? {
            return Ok(false);
        }
    }
    for column in attribute.columns {
        let column = fields(column)?;
        let Some(col) = ibcmd_form_schema::InitialFormColumn::from_raw(&column) else {
            return Ok(false);
        };
        if col.id.trim().parse::<i64>().is_err()
            || !valid(col.name, col.title, col.pattern, col.rights, col.options)
        {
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
    validate_framing(layout, source_controls, false)
}

fn validate_framing(layout: &str, source_controls: bool, source_overlay: bool) -> Result<()> {
    let mut root = fields(layout).context("native root complete framing")?;
    let prefix = root_prefix_schema(&root)
        .context("managed-form root has an incomplete or unknown required prefix/child list")?;
    let (header, trailer) = root.split_at_mut(prefix.trailer_start());
    if source_overlay {
        // Only the borrowed validation view changes. A no-op keeps the
        // original stream, including its original root marker.
        let marker = header.first_mut().context("missing root marker")?;
        *marker = ibcmd_form_schema::source_overlay_trailer_marker(marker, trailer);
    }
    ensure!(
        form_root_trailer_optional_blocks(header.first().copied(), trailer).is_some(),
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

#[cfg(test)]
mod admission_tests {
    use super::*;

    #[test]
    fn initial_admission_requires_whole_pattern_members() {
        let accept = |s: &str| valid_name_and_type(r#""Value""#, s, &BTreeMap::new());
        for item in [
            r#"{"B"}"#,
            r#"{"D","D"}"#,
            r#"{"N",10,2,0}"#,
            r#"{"S",42,1}"#,
        ] {
            assert!(accept(&format!(r#"{{"Pattern",{item}}}"#)), "{item}");
        }
        for item in [
            r#"{"B",999}"#,
            r#"{"D","Z"}"#,
            r#"{"N",9,10,0}"#,
            r#"{"S",42,5}"#,
            r##"{"#",409b9a53-7f7e-4178-86c1-33176c7c7a7a,extra}"##,
        ] {
            assert!(!accept(&format!(r#"{{"Pattern",{item}}}"#)), "{item}");
        }
    }
}
