//! Compare the exact candidate handed to the caller with its source before
//! any storage route can publish it. Module-only patches have no XML to check.
use super::*;
use ibcmd_core::artifact::ProfileId;
use ibcmd_form_body::form_body::{FormParseContext, extract_form_body_xml_from_body_timed};
use ibcmd_form_body::layout_8_5_1::{down_convert_form_body_8_5_1, is_form_body_8_5_1};
use ibcmd_form_schema::FormBodyEnvelopeSchema;

pub(super) fn standalone(
    base_blob: &[u8],
    form_xml: &[u8],
    module_text: Option<&[u8]>,
    source: Option<&dyn MetadataSource>,
    assets: Option<&Path>,
) -> Result<PackedRawDeflatedBlob> {
    let refs = BTreeMap::new();
    patch(
        base_blob,
        form_xml,
        module_text,
        source,
        assets,
        FormParseContext::new(
            &BTreeMap::new(),
            &BTreeSet::new(),
            &Default::default(),
            &refs,
            &Default::default(),
            &Default::default(),
            &Default::default(),
            None,
            None,
        ),
        &refs,
    )
}

/// CF overlay can supply the same metadata indexes used for offline export.
#[doc(hidden)]
pub fn pack_form_overlay_with_context(
    base_blob: &[u8],
    form_xml: &[u8],
    context: FormParseContext<'_>,
    refs: &BTreeMap<String, String>,
) -> Result<PackedRawDeflatedBlob> {
    patch(base_blob, form_xml, None, None, None, context, refs)
}

fn patch(
    base_blob: &[u8],
    form_xml: &[u8],
    module_text: Option<&[u8]>,
    source: Option<&dyn MetadataSource>,
    assets: Option<&Path>,
    mut context: FormParseContext<'_>,
    refs: &BTreeMap<String, String>,
) -> Result<PackedRawDeflatedBlob> {
    if form::load_8_5_1::is_xml_2_22_form(form_xml) {
        anyhow::bail!(
            "2.22 Form overlay cannot safely patch the stored layout and its 8.5 properties"
        );
    }
    let inflated = inflate_raw(base_blob).context("failed to inflate base Form body blob")?;
    let plain = String::from_utf8(inflated).context("base Form body blob is not valid UTF-8")?;
    if form_xml.is_empty() {
        return pack_form_template(plain, None, module_text, source, assets);
    }
    let modern = form::load_8_5_1::is_xml_2_21_form(form_xml);
    if modern {
        context = context.with_dcs_profiles(
            ProfileId::parse("provider:mssql-legacy")?,
            ProfileId::parse("xml-2.21")?,
        );
    }
    let original = render(&parse_form_body_plain(&plain)?, &context, refs, modern)?;
    // A source that already describes the stored form needs no reconstruction
    // of opaque sections, even if the caller also replaces the module.
    let same = original
        .as_ref()
        .is_some_and(|xml| ibcmd_xml::equal_ignoring_source_formatting(form_xml, xml.as_bytes()));
    let edits = original
        .as_ref()
        .filter(|_| !same)
        .and_then(|stored| ibcmd_xml::form_overlay_patch_input(form_xml, stored.as_bytes()));
    let mut properties = (!same)
        .then(|| {
            adopted_form::parse_template_form(
                edits.as_ref().map_or(form_xml, |edit| edit.xml.as_slice()),
            )
        })
        .transpose()?;
    if original.is_some()
        && let Some(properties) = &mut properties
    {
        properties.read_only.get_or_insert(false);
        if let Some(edit) = edits {
            properties.attributes_present &= !edit.unchanged_attributes;
            properties.commands_present &= !edit.unchanged_commands;
        }
    }
    let candidate = pack_form_template(plain, properties.as_ref(), module_text, source, assets)?;
    let body = parse_form_body_blob(&candidate.blob)?;
    match render(&body, &context, refs, modern)? {
        Some(actual) => {
            if let Some(reason) = ibcmd_xml::form_overlay_difference(form_xml, actual.as_bytes()) {
                anyhow::bail!("{reason}");
            }
        }
        None if original.is_none() => {
            let name = properties
                .as_ref()
                .and_then(|p| {
                    p.child_items
                        .first()
                        .map(|item| item.name.as_str())
                        .or_else(|| p.auto_command_bar.as_ref().map(|bar| bar.name.as_str()))
                })
                .unwrap_or("unnamed form");
            eprintln!(
                "warning: Form overlay {name:?} cannot verify unknown layout (revision {}, root {})",
                body.revision.declared_marker(),
                root_marker(&body)
            );
        }
        None => anyhow::bail!(
            "Form overlay requested readable Form.xml, resulting body cannot be read (root {})",
            root_marker(&body)
        ),
    }
    Ok(candidate)
}

fn root_marker(body: &ParsedFormBodyBlob) -> &str {
    body.layout
        .trim_start_matches('{')
        .split([',', '}'])
        .next()
        .unwrap_or_default()
        .trim()
}

fn render(
    body: &ParsedFormBodyBlob,
    context: &FormParseContext<'_>,
    refs: &BTreeMap<String, String>,
    modern: bool,
) -> Result<Option<String>> {
    // The fragment reader is deliberately more permissive than the exporter.
    if FormBodyEnvelopeSchema::from_tail_count(
        body.revision.declared_marker(),
        body.trailing_fields,
    )
    .and_then(|schema| schema.root_kind(root_marker(body)))
    .is_none()
    {
        return Ok(None);
    }
    let converted = if is_form_body_8_5_1(body) {
        let Ok(converted) = down_convert_form_body_8_5_1(body) else {
            return Ok(None);
        };
        Some(converted)
    } else {
        None
    };
    let classic = converted.as_ref().map_or(body, |(layout, _)| layout);
    let Some(xml) = extract_form_body_xml_from_body_timed(classic, context, None) else {
        return Ok(None);
    };
    if !modern {
        return Ok(Some(xml));
    }
    // A failed dialect projection of a readable body is a refusal.
    let xml = if let Some((_, facts)) = converted {
        form::xml_2_21_writer::apply_form_facts_8_5_1(xml, &facts, refs, None, false)?.0
    } else {
        use ibcmd_format_schema::{ProfileId, form_xml_order::child_order_2_21};
        ibcmd_ir::form_xml_codec::migrate_form_xml(
            &xml,
            ProfileId::V8_3_27,
            ProfileId::V8_5_1,
            child_order_2_21,
        )?
    };
    Ok(Some(xml.replacen(
        r#"version="2.20""#,
        r#"version="2.21""#,
        1,
    )))
}
