//! Whole-form replacement and independent module edits.
use super::*;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub enum FormModule<'a> {
    Keep,
    /// Keep the original token from the verified plaintext of this same row.
    KeepDecoded(&'a str),
    Set(&'a [u8]),
}

fn unpack(blob: &[u8]) -> Result<String> {
    String::from_utf8(inflate_raw(blob)?).context("Form body is not valid UTF-8")
}

/// Replace only the quoted token. No XML parser or layout writer participates.
pub fn replace_form_module(stored: &[u8], text: &[u8]) -> Result<PackedRawDeflatedBlob> {
    splice(stored.to_vec(), &module_literal(text)?)
}

fn module_literal(bytes: &[u8]) -> Result<String> {
    let text = std::str::from_utf8(bytes).context("Form module text is not valid UTF-8")?;
    Ok(format_1c_string(text.trim_start_matches('\u{feff}')))
}

fn splice(mut blob: Vec<u8>, token: &str) -> Result<PackedRawDeflatedBlob> {
    let mut plain = unpack(&blob)?;
    let range = FormBodyContainer::parse(&plain)?.module_range;
    if &plain[range.clone()] != token {
        plain.replace_range(range, token);
        blob = deflate_raw(plain.as_bytes())?;
    }
    Ok(PackedRawDeflatedBlob {
        output_sha256: hex_sha256(&blob),
        plain_bytes: plain.len(),
        blob,
    })
}

/// Render both rows with the caller's export context (including dialect,
/// owner and extension). Only an unchanged export may bypass the import writer.
pub fn replace_form_body(
    stored: &[u8],
    xml: &[u8],
    module: FormModule<'_>,
    source: Option<&dyn MetadataSource>,
    items: Option<&Path>,
    adopted: bool,
    export: impl FnMut(&[u8]) -> Result<Vec<u8>>,
) -> Result<PackedRawDeflatedBlob> {
    replace_form_body_for_target(
        stored,
        xml,
        module,
        source,
        items,
        FormTarget {
            adopted,
            promote_to: None,
        },
        export,
    )
}

pub struct FormTarget {
    pub adopted: bool,
    /// Set only for XML 2.20 being written as root 59.
    pub promote_to: Option<ibcmd_format_schema::ProfileId>,
}

/// Migrate the two independent Form documents with the same IR rules used
/// when exporting a carried 8.3 layout on 8.5. Retain the original request
/// for read-back, including the dialect of its snapshot.
fn promote(xml: &[u8], profile: ibcmd_format_schema::ProfileId) -> Result<Vec<u8>> {
    use ibcmd_format_schema::{ProfileId, form_xml_order::child_order_2_21};
    use ibcmd_xml::{
        Attribute, AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter,
    };

    let xml = std::str::from_utf8(xml)?;
    let migrate = |text: &str| {
        ibcmd_ir::form_xml_codec::migrate_form_xml(
            text,
            ProfileId::V8_3_27,
            profile,
            child_order_2_21,
        )
    };
    let versioned = |element: &XmlElement, children| {
        let attributes = element
            .attributes()
            .iter()
            .map(|a| match a.kind() {
                AttributeKind::Ordinary(name)
                    if name.raw() == ibcmd_form_schema::FORM_VERSION_ATTRIBUTE =>
                {
                    Attribute::ordinary(name.clone(), profile.xml_version())
                }
                _ => a.clone(),
            })
            .collect();
        XmlElement::with_parts(element.name().clone(), attributes, children)
    };
    let document = XmlReader::from_slice(migrate(xml)?.as_bytes())?;
    let root = document.root();
    let mut children = root.children().to_vec();
    if let Some((_, base)) = adopted_form::split_form_base_xml(xml)? {
        let base = XmlReader::from_slice(migrate(&base)?.as_bytes())?;
        for node in &mut children {
            if let XmlNode::Element(element) = node
                && element.name().local() == ibcmd_form_schema::FORM_BASE_ELEMENT
            {
                *element = versioned(element, base.root().children().to_vec());
            }
        }
    }
    let document = document.with_root(versioned(root, children));
    Ok(XmlWriter::to_vec(&document, LexicalPolicy::Preserve)?)
}

// Normalize physical CRLF before XML decoding. A character reference
// such as &#13; must still be a distinct character after decoding.
fn comparison_xml(xml: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if xml.contains(&b'\r')
        && let Ok(text) = std::str::from_utf8(xml)
    {
        return std::borrow::Cow::Owned(text.replace("\r\n", "\n").into_bytes());
    }
    std::borrow::Cow::Borrowed(xml)
}

pub fn overlay_form_xml_equal(left: &[u8], right: &[u8]) -> bool {
    left == right
        || ibcmd_xml::equal_ignoring_source_formatting(
            &comparison_xml(left),
            &comparison_xml(right),
        )
}

/// Detailed import diagnostics follow the overlay's physical newline rules.
pub fn form_readback_differences(request: &[u8], actual: &[u8]) -> Result<Vec<String>> {
    Ok(ibcmd_xml::form_readback_differences(
        &comparison_xml(request),
        &comparison_xml(actual),
    )?)
}

pub fn form_readback_without_names(request: &[u8], actual: &[u8]) -> Result<(Vec<String>, usize)> {
    Ok(ibcmd_xml::form_readback_without_names(
        &comparison_xml(request),
        &comparison_xml(actual),
    )?)
}

pub fn replace_form_body_for_target(
    stored: &[u8],
    xml: &[u8],
    module: FormModule<'_>,
    source: Option<&dyn MetadataSource>,
    items: Option<&Path>,
    target: FormTarget,
    mut export: impl FnMut(&[u8]) -> Result<Vec<u8>>,
) -> Result<PackedRawDeflatedBlob> {
    anyhow::ensure!(
        form::load_8_5_1::has_supported_form_version(xml),
        "Form.xml requires a supported Form version (2.20, 2.21 or 2.22)"
    );
    let original = export(stored).context("cannot export stored Form.xml")?;
    if overlay_form_xml_equal(&original, xml) {
        return match module {
            FormModule::Keep | FormModule::KeepDecoded(_) => Ok(PackedRawDeflatedBlob {
                blob: stored.to_vec(),
                plain_bytes: match module {
                    FormModule::KeepDecoded(plain) => plain.len(),
                    _ => inflate_raw(stored)?.len(),
                },
                output_sha256: hex_sha256(stored),
            }),
            FormModule::Set(text) => replace_form_module(stored, text),
        };
    }

    // Formatting a fresh 8.3 body normalizes line endings even inside quoted
    // literals. Insert the requested token only after that pass.
    let compile = |input: &[u8]| {
        let promoted = target
            .promote_to
            .map(|profile| promote(input, profile))
            .transpose()?;
        let fresh = pack_native_form_body_blob_options(
            promoted.as_deref().unwrap_or(input),
            None,
            source,
            items,
            None,
            target.adopted,
        )
        .map_err(|error| {
            // Only the 8.3 writer accepts external declarations. A missing
            // local binding can also be a typo, so keep the original reason.
            if target.adopted
                && promoted.is_none()
                && !writes_8_5_layout(input)
                && let Some(missing) = error.downcast_ref::<MissingFormDeclaration>()
            {
                let message = format!(
                    "unresolved declaration {} (inherited bindings require the main configuration)",
                    missing.path
                );
                error.context(message)
            } else {
                error
            }
        })?;
        if promoted.is_some() {
            use ibcmd_form_body::layout_8_5_1::is_form_body_8_5_1;
            anyhow::ensure!(
                is_form_body_8_5_1(&parse_form_body_blob(&fresh.blob)?),
                "expected root 59"
            );
        }
        Ok::<_, anyhow::Error>(fresh)
    };
    let fresh = if target.promote_to.is_some() {
        compile(xml).context("cannot build root 59 from Form.xml 2.20")?
    } else {
        compile(xml)?
    };
    let token = match module {
        FormModule::Keep => {
            let plain = unpack(stored)?;
            let range = FormBodyContainer::parse(&plain)?.module_range;
            plain[range].to_owned()
        }
        FormModule::KeepDecoded(plain) => {
            let range = FormBodyContainer::parse(plain)?.module_range;
            plain[range].to_owned()
        }
        FormModule::Set(text) => module_literal(text)?,
    };
    let candidate = splice(fresh.blob, &token)?;
    let actual = export(&candidate.blob).context("cannot export rebuilt Form.xml")?;
    let request = comparison_xml(xml);
    let back = comparison_xml(&actual);
    if !ibcmd_xml::equal_ignoring_source_formatting(&request, &back) {
        use ibcmd_xml::source_defaults::overlay_form_readback_equal;
        let matches = overlay_form_readback_equal(&request, &back)
            || project_form_handler_slots_with_losses(xml, target.adopted).is_some_and(
                |projection| {
                    !projection.dropped.is_empty()
                        && overlay_form_readback_equal(&comparison_xml(&projection.xml), &back)
                },
            );
        if matches {
            // Explicit defaults may disappear only if the omitted spelling
            // produces precisely the same fresh body, before module splicing.
            let implicit = compile(&actual).context("cannot verify implicit Form.xml defaults")?;
            let expected = splice(implicit.blob, &token)?;
            anyhow::ensure!(
                inflate_raw(&candidate.blob)? == inflate_raw(&expected.blob)?,
                "Form.xml defaults changed the rebuilt body: {}",
                ibcmd_xml::readback_difference(&request, &back)
                    .unwrap_or_else(|| "invalid Form.xml".to_owned())
            );
            return Ok(candidate);
        }
        let difference = ibcmd_xml::readback_difference(&request, &back)
            .unwrap_or_else(|| "invalid Form.xml".to_owned());
        anyhow::bail!("Form.xml differs after rebuilding: {difference}");
    }
    Ok(candidate)
}
