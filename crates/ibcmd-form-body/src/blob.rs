//! A form body record and its reader (from `src/module_blob.rs`, which
//! re-exports the two types under their old public paths, reaches the reader
//! and the container by their old names through imports, and keeps the
//! inflating entry point `parse_form_body_blob`). The reader moved unchanged
//! but for one mechanical clippy fix (`needless_borrow` in
//! `parse_form_body_plain`) and the revision reader, a root trait over this
//! crate's type there and a private method here.

use std::ops::Range;

use anyhow::{Context, Result, anyhow, ensure};
use ibcmd_1c_text::{decode_base64_mime, extract_base64_payload};

use crate::form_body::{decode_form_server_state_chunks, parse_form_setting_string};
use crate::form_root_42;
use crate::record_text::{parse_1c_quoted_string, scan_braced_fields};

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct ParsedFormBodyBlob {
    /// The container revision the record declared in its own first slot.
    pub revision: FormBodyRevision,
    pub layout: String,
    pub module_text: String,
    pub trailing: Vec<String>,
    pub trailing_fields: usize,
}

impl ParsedFormBodyBlob {
    /// Validate the native control graph independently of adoption/attribute
    /// envelope semantics. Conversion is a temporary view; stored bytes remain
    /// untouched. Initial publication also validates its complete envelope.
    pub fn validate_native_layout(&self) -> Result<()> {
        if crate::layout_8_5_1::is_form_body_8_5_1(self) {
            let layout = crate::layout_8_5_1::initial_layout(&self.layout)?;
            crate::strict::validate_root_framing(&layout, false)
        } else {
            crate::strict::validate_root_framing(&self.layout, false)
        }
    }
}

/// The container revision a Form body declares in its own first slot.
///
/// Both admitted revisions carry the identical ten-slot container -- marker,
/// layout, module text, five blocks and two scalars. Measured over every form
/// of all eight stand corpora (22,646 forms): revision `4` on 22,535 managed
/// forms of all eight, revision `3` on 102 managed forms of ERP УХ 3.2.12.6
/// only, and no other value anywhere. Layout revision `49` occurs under both
/// container revisions, layout `50` only under `4`. See
/// `docs/evidence/uh-form-body-container-revision-20260826.md`.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormBodyRevision {
    V3,
    V4,
}

impl FormBodyRevision {
    pub const fn declared_marker(self) -> &'static str {
        match self {
            Self::V3 => "3",
            Self::V4 => "4",
        }
    }
}

pub fn parse_form_body_plain(plain: &str) -> Result<ParsedFormBodyBlob> {
    // An older platform's root-`42` form is read as 8.3.27 re-saves it.
    let upgraded = form_root_42::upgrade_root_42_body(plain);
    parse_declared_form_body(upgraded.as_deref().unwrap_or(plain))
}

/// Publication validates the exact stored envelope before any export upgrade.
pub(crate) fn parse_declared_form_body(plain: &str) -> Result<ParsedFormBodyBlob> {
    let container = FormBodyContainer::parse(plain)?;
    let layout = plain[container.layout_range.clone()].trim().to_string();
    let module_text = parse_1c_quoted_string(plain[container.module_range.clone()].trim())
        .context("Form body module text field is not a quoted string")?;
    Ok(ParsedFormBodyBlob {
        revision: container.revision,
        layout,
        module_text,
        trailing: container
            .trailing_ranges
            .into_iter()
            .map(|range| plain[range].trim().to_string())
            .collect(),
        trailing_fields: container.trailing_fields,
    })
}

/// Reading the revision a record declares is a step of the container check
/// alone, so it is not public.
impl FormBodyRevision {
    /// Reads the revision the record itself declares. Fail-closed: an
    /// undeclared or unnamed revision is refused, never assumed.
    fn parse(declared: Option<&str>, root: Option<&str>) -> Result<Self> {
        match declared {
            Some("3") => Ok(Self::V3),
            Some("4") => Ok(Self::V4),
            Some(other) => match root {
                Some(root) => Err(anyhow!(
                    "Form body declares unsupported container revision {other} (root revision {root})"
                )),
                None => Err(anyhow!(
                    "Form body declares unsupported container revision {other}"
                )),
            },
            None => Err(anyhow!("Form body declares no container revision")),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FormBodyContainer {
    revision: FormBodyRevision,
    pub layout_range: Range<usize>,
    pub module_range: Range<usize>,
    pub trailing_ranges: Vec<Range<usize>>,
    trailing_fields: usize,
}

impl FormBodyContainer {
    /// Read the stored marker before any export-only layout conversion.
    pub fn root_revision(plain: &str) -> Result<&str> {
        let container = Self::parse(plain)?;
        declared_root_revision(plain, Some(&container.layout_range))
            .context("missing managed form root revision")
    }

    /// Validate unchanged initial storage without making the derived offsets
    /// of an older layout available to callers as writable source offsets.
    pub fn validate_retained(
        plain: &str,
        type_refs: &std::collections::BTreeMap<String, String>,
    ) -> Result<()> {
        let checked = form_root_42::retained::view(plain, type_refs)?;
        Self::parse_complete(checked.as_deref().unwrap_or(plain), type_refs).map(drop)
    }

    /// Strict admission for an unchanged, non-adopted initial configuration form.
    /// The exporter reader `parse` retains its existing tolerant contract.
    pub fn parse_complete(
        plain: &str,
        type_refs: &std::collections::BTreeMap<String, String>,
    ) -> Result<Self> {
        crate::strict::validate(plain, type_refs)?;
        Self::parse(plain)
    }

    pub fn parse(plain: &str) -> Result<Self> {
        let body_start = plain
            .find('{')
            .ok_or_else(|| anyhow!("Form body has no braced payload"))?;
        let fields = scan_braced_fields(plain, body_start)?;
        let revision = FormBodyRevision::parse(
            fields.first().map(|range| plain[range.clone()].trim()),
            declared_root_revision(plain, fields.get(1)),
        )?;
        let layout_range = fields
            .get(1)
            .ok_or_else(|| anyhow!("Form body has no layout field"))?
            .clone();
        validate_form_body_layout(plain[layout_range.clone()].trim())?;
        let module_range = fields
            .get(2)
            .ok_or_else(|| anyhow!("Form body has no module text field"))?
            .clone();
        if parse_1c_quoted_string(plain[module_range.clone()].trim()).is_err() {
            return Err(anyhow!(
                "Form body module text field is not a quoted string"
            ));
        }
        Ok(Self {
            revision,
            layout_range,
            module_range,
            trailing_ranges: fields.iter().skip(3).cloned().collect(),
            trailing_fields: fields.len().saturating_sub(3),
        })
    }
}

fn declared_root_revision<'a>(plain: &'a str, layout: Option<&Range<usize>>) -> Option<&'a str> {
    let layout = plain[layout?.clone()].trim();
    if !layout.starts_with('{') {
        return None;
    }
    let fields = scan_braced_fields(layout, 0).ok()?;
    let marker = layout[fields.first()?.clone()].trim();
    (!marker.is_empty() && marker.bytes().all(|b| b.is_ascii_digit())).then_some(marker)
}

fn validate_form_body_layout(layout: &str) -> Result<()> {
    let fields = scan_braced_fields(layout, 0)?;
    if !fields.first().is_some_and(|range| {
        layout[range.clone()]
            .trim()
            .chars()
            .all(|ch| ch.is_ascii_digit())
    }) {
        return Err(anyhow!(
            "Form body layout field does not start with a numeric marker"
        ));
    }
    validate_period_field_records(layout)?;
    Ok(())
}

fn validate_period_field_records(record: &str) -> Result<()> {
    use ibcmd_form_schema::FormPeriodFieldSchema;
    let mut pending = vec![(record, 0_usize)];
    while let Some((record, depth)) = pending.pop() {
        if depth > ibcmd_core::limits::DEFAULT_MAX_CONTAINER_DEPTH {
            return Err(anyhow!(
                "Form body nesting exceeds the fixed container depth limit"
            ));
        }
        let ranges = scan_braced_fields(record, 0)?;
        let fields = ranges
            .iter()
            .map(|range| record[range.clone()].trim())
            .collect::<Vec<_>>();
        if let Some(slot) = FormPeriodFieldSchema::options_slot_for_record(&fields) {
            if !FormPeriodFieldSchema::record_header_is_measured(&fields) {
                return Err(anyhow!("PeriodField has an unmeasured record header"));
            }
            let bag = fields
                .get(slot)
                .ok_or_else(|| anyhow!("PeriodField has no property bag"))?;
            let bag_ranges = scan_braced_fields(bag, 0)?;
            let options = bag_ranges
                .iter()
                .map(|range| bag[range.clone()].trim())
                .collect::<Vec<_>>();
            if !FormPeriodFieldSchema::record_options_are_measured(&fields, &options) {
                return Err(anyhow!(
                    "PeriodField has an unmeasured property bag; no form is published"
                ));
            }
        }
        for field in fields {
            if field
                .strip_prefix('{')
                .is_some_and(|rest| !rest.starts_with('#'))
            {
                pending.push((field, depth + 1));
            }
        }
    }
    Ok(())
}

/// Searches a managed form for native type IDs. The module text is separate
/// from the layout and property records. Binary picture payloads carry no type
/// patterns, while embedded XML and DynamicList ServerState can contain TypeId.
pub fn managed_form_uses_type(plain: &str, references: &[String]) -> Result<bool> {
    let ParsedFormBodyBlob {
        layout, trailing, ..
    } = parse_form_body_plain(plain)?;
    let server_state = ibcmd_schema::bundled_dcs_form_server_state_policy()?;
    for record in std::iter::once(&layout).chain(&trailing) {
        if contains_reference(record, references)
            || embedded_type_reference(record, references, server_state.property_bag_key())?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Inspect the declarative value of an ordinary form's stored form element.
pub fn ordinary_form_records_use_type(plain: &str, references: &[String]) -> Result<bool> {
    let record = plain.trim_start_matches('\u{feff}').trim();
    ensure!(
        ibcmd_1c_text::scan_1c_braced_value(record, 0) == Some(record.len()),
        "ordinary form layout is not a complete brace record"
    );
    let server_state = ibcmd_schema::bundled_dcs_form_server_state_policy()?;
    Ok(contains_reference(record, references)
        || embedded_type_reference(record, references, server_state.property_bag_key())?)
}

fn contains_reference(text: &str, references: &[String]) -> bool {
    let text = text.to_ascii_lowercase();
    references.iter().any(|reference| text.contains(reference))
}

fn embedded_type_reference(
    record: &str,
    references: &[String],
    server_state_key: &str,
) -> Result<bool> {
    let mut pending = vec![(record.trim(), 0)];
    while let Some((value, depth)) = pending.pop() {
        ensure!(
            depth <= ibcmd_core::limits::DEFAULT_MAX_CONTAINER_DEPTH,
            "form type dependency scan exceeded the container depth limit"
        );
        let Some(record_body) = value.strip_prefix('{') else {
            continue;
        };
        if record_body.starts_with('#') {
            let Some(encoded) = extract_base64_payload(value) else {
                continue;
            };
            let decoded =
                decode_base64_mime(encoded).context("invalid embedded Base64 form payload")?;
            if let Ok(text) = std::str::from_utf8(&decoded)
                && text
                    .trim_start_matches('\u{feff}')
                    .trim_start()
                    .starts_with('<')
                && contains_reference(text, references)
            {
                return Ok(true);
            }
            continue;
        }
        let ranges = scan_braced_fields(value, 0)?;
        let fields = ranges
            .iter()
            .map(|range| value[range.clone()].trim())
            .collect::<Vec<_>>();
        for pair in fields.windows(2) {
            if parse_1c_quoted_string(pair[0]).ok().as_deref() == Some(server_state_key)
                && let Some(encoded) = parse_form_setting_string(pair[1])
            {
                let decoded = decode_base64_mime(&encoded)
                    .and_then(|bytes| decode_form_server_state_chunks(&bytes))
                    .context("unreadable managed-form ServerState")?;
                let text = std::str::from_utf8(&decoded)
                    .context("managed-form ServerState XML is not UTF-8")?;
                ensure!(
                    text.trim_start_matches('\u{feff}')
                        .trim_start()
                        .starts_with('<'),
                    "unrecognized managed-form ServerState document"
                );
                if contains_reference(text, references) {
                    return Ok(true);
                }
            }
        }
        pending.extend(
            fields
                .into_iter()
                .filter(|field| field.starts_with('{'))
                .map(|field| (field, depth + 1)),
        );
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form_body::encode_form_server_state_chunks;
    use ibcmd_1c_text::encode_base64;

    #[test]
    fn scans_type_ids_inside_server_state_and_base64_xml() {
        let type_id = uuid::Uuid::from_u128(0x123).to_string();
        let references = vec![type_id.clone()];
        let xml = format!("<settings><TypeId>{type_id}</TypeId></settings>");
        let chunks = encode_form_server_state_chunks(xml.as_bytes(), &[xml.len()]).unwrap();
        let state = encode_base64(&chunks);
        let server_state = format!(r#"{{4,{{49}},"",{{"ServerState",{{"S","{state}"}}}}}}"#);
        let appearance = encode_base64(xml.as_bytes());
        let embedded = format!(r#"{{4,{{49}},"",{{#base64:{appearance}}}}}"#);
        let picture = encode_base64(&[0xfe, 0x98]);
        let unrelated = format!(r#"{{4,{{49}},"",{{#base64:{picture}}}}}"#);

        assert!(managed_form_uses_type(&server_state, &references).unwrap());
        assert!(managed_form_uses_type(&embedded, &references).unwrap());
        assert!(!managed_form_uses_type(&unrelated, &references).unwrap());
    }

    #[test]
    fn accepts_an_unrelated_attribute_named_like_the_server_state_property() {
        let attribute = r#"{4,{49},"",{9,{42},0,"ServerState",{1,0},"Description"}}"#;
        assert!(!managed_form_uses_type(attribute, &[]).unwrap());
    }

    #[test]
    fn refuses_unreadable_managed_form_server_state() {
        let malformed = r#"{4,{49},"",{"ServerState",{"S","SGVsbG8="}}}"#;
        let error = managed_form_uses_type(malformed, &[]).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unreadable managed-form ServerState")
        );
    }

    #[test]
    fn unsupported_container_revision_reports_both_container_and_root_revisions() {
        let error = parse_form_body_plain(r#"{2,{35,0},"",{4,0}}"#).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("container revision 2") && message.contains("root revision 35"),
            "unexpected diagnostic: {message}"
        );

        let error = FormBodyContainer::parse(r#"{5,{50,0},"",{4,0}}"#).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("container revision 5") && message.contains("root revision 50"),
            "unexpected diagnostic: {message}"
        );

        let error = FormBodyContainer::parse(r#"{5,"not-a-root",""}"#).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unsupported container revision 5")
        );
    }
}
