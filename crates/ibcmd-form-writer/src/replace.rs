//! Whole-form replacement and independent module edits.
use super::*;

#[cfg(test)]
#[path = "replace_tests.rs"]
mod tests;

#[derive(Clone, Copy)]
pub enum FormModule<'a> {
    Keep,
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
    mut export: impl FnMut(&[u8]) -> Result<Vec<u8>>,
) -> Result<PackedRawDeflatedBlob> {
    anyhow::ensure!(
        form::load_8_5_1::has_supported_form_version(xml),
        "Form.xml requires a supported Form version (2.20, 2.21 or 2.22)"
    );
    let original = export(stored).context("cannot export stored Form.xml")?;
    if original == xml || ibcmd_xml::equal_ignoring_source_formatting(&original, xml) {
        return match module {
            FormModule::Keep => Ok(PackedRawDeflatedBlob {
                blob: stored.to_vec(),
                plain_bytes: inflate_raw(stored)?.len(),
                output_sha256: hex_sha256(stored),
            }),
            FormModule::Set(text) => replace_form_module(stored, text),
        };
    }

    // Formatting a fresh 8.3 body normalizes line endings even inside quoted
    // literals. Insert the requested token only after that pass.
    let fresh = pack_native_form_body_blob_options(xml, None, source, items, None, adopted)?;
    let candidate = match module {
        FormModule::Keep => {
            let plain = unpack(stored)?;
            let range = FormBodyContainer::parse(&plain)?.module_range;
            splice(fresh.blob, &plain[range])?
        }
        FormModule::Set(text) => splice(fresh.blob, &module_literal(text)?)?,
    };
    let actual = export(&candidate.blob).context("cannot export rebuilt Form.xml")?;
    if !ibcmd_xml::equal_ignoring_source_formatting(xml, &actual)
        && !ibcmd_xml::source_defaults::form_source_input_equal(xml, &actual)
        && !ibcmd_xml::source_defaults::managed_form_load_equal(xml, &actual)
    {
        let difference = ibcmd_xml::readback_difference(xml, &actual)
            .unwrap_or_else(|| "invalid Form.xml".to_owned());
        anyhow::bail!("Form.xml differs after rebuilding: {difference}");
    }
    Ok(candidate)
}
