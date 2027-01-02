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
