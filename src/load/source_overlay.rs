//! Checked source adapters for the existing native module and Form frames.
//!
//! Their outer streams have already been decoded by the source CF reader.
//! The original element headers and the non-module bytes of a Form body
//! belong to the base. Only the previously measured module field is changed.

use std::{io::Cursor, path::Path};

use anyhow::{Context, Result, ensure};
use ibcmd_core::{
    limits::ResourceLimits, source_policy::SourceOperationPolicy, storage::StorageBuildError,
};
use ibcmd_module_blob::v8_container::V8Element;
use ibcmd_v8::{format::Revision, reader::StreamingReader};

type Check<'a> = dyn FnMut() -> Result<(), StorageBuildError> + 'a;

fn reserve(bytes: &mut Vec<u8>, size: usize) -> Result<()> {
    bytes
        .try_reserve_exact(size)
        .map_err(|error| StorageBuildError::AllocationFailed {
            resource: "source module frame bytes",
            reason: error.to_string(),
        })?;
    Ok(())
}

fn append(bytes: &mut Vec<u8>, data: &[u8], check: &mut Check<'_>) -> Result<()> {
    for chunk in data.chunks(8192) {
        check()?;
        bytes.extend_from_slice(chunk);
    }
    Ok(())
}

pub(super) fn read_module_text(
    root: &Path,
    relative: &str,
    check: &mut Check<'_>,
) -> Result<Vec<u8>> {
    let bytes =
        ibcmd_xml::source_tree::read_regular_source_bytes_checked(&root.join(relative), check)
            .with_context(|| format!("failed to read {relative}"))?;
    normalize_module_text(&bytes, relative, check)
}

fn normalize_module_text(bytes: &[u8], relative: &str, check: &mut Check<'_>) -> Result<Vec<u8>> {
    let body = bytes.strip_prefix(super::UTF8_BOM).unwrap_or(bytes);
    check()?;
    ensure!(
        std::str::from_utf8(body).is_ok(),
        "{relative}: module text must be UTF-8 (save the file as UTF-8)"
    );
    let mut additions = 0usize;
    let mut previous = None;
    for chunk in bytes.chunks(8192) {
        check()?;
        for &byte in chunk {
            if byte == super::LF && previous != Some(super::CR) {
                additions = additions
                    .checked_add(1)
                    .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
            }
            previous = Some(byte);
        }
    }
    let size = bytes
        .len()
        .checked_add(additions)
        .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    let mut text = Vec::new();
    reserve(&mut text, size)?;
    previous = None;
    for chunk in bytes.chunks(8192) {
        check()?;
        for &byte in chunk {
            if byte == super::LF && previous != Some(super::CR) {
                text.push(super::CR);
            }
            text.push(byte);
            previous = Some(byte);
        }
    }
    check()?;
    Ok(text)
}

/// The same Format15 info/text inheritance as the compatibility packer,
/// without its fixed input accounting or copying the old text payload.
pub(super) fn pack_module_plain(
    base: &[u8],
    text: Vec<u8>,
    check: &mut Check<'_>,
) -> Result<Vec<u8>> {
    let limits = ResourceLimits::for_input_bytes(base.len() as u64);
    let mut reader = StreamingReader::open_with_policy(
        Cursor::new(base),
        limits,
        SourceOperationPolicy::Source,
        check,
    )
    .context("failed to parse base module frame")?;
    ensure!(
        reader.index().revision == Revision::Format15,
        "module body does not have a Format15 frame"
    );
    let mut info_index = None;
    let mut text_index = None;
    for (index, entry) in reader.index().entries.iter().enumerate() {
        check()?;
        ensure!(
            entry.data.is_some(),
            "element {} has an absent data address",
            entry.name
        );
        match entry.name.as_str() {
            "info" => ensure!(
                info_index.replace(index).is_none(),
                "duplicate module info element"
            ),
            "text" => ensure!(
                text_index.replace(index).is_none(),
                "duplicate module text element"
            ),
            _ => {}
        }
    }
    // The measured legacy packer inherits information only from a base
    // that actually held a text entry. A frame lacking text uses defaults.
    let (info, text_header) = if let Some(text_index) = text_index {
        let info = if let Some(index) = info_index {
            Some(V8Element {
                name: "info".to_owned(),
                header: reader.read_entry_header(index)?,
                data: reader
                    .read_entry_data_checked(index, check)?
                    .context("module info data disappeared")?,
            })
        } else {
            None
        };
        check()?;
        (info, Some(reader.read_entry_header(text_index)?))
    } else {
        (None, None)
    };
    Ok(ibcmd_module_blob::pack_module_blob_from_frame_checked(
        text,
        info,
        text_header,
        &mut || check().map_err(Into::into),
    )?
    .blob)
}

/// Rewrite only the native quoted module field; preserve the rest of the
/// decoded Form body byte for byte, exactly as the existing module writer.
pub(super) fn pack_form_plain(base: &[u8], text: &[u8], check: &mut Check<'_>) -> Result<Vec<u8>> {
    check()?;
    let plain = std::str::from_utf8(base).context("base Form body blob is not valid UTF-8")?;
    let module = std::str::from_utf8(text)
        .context("Form module text is not valid UTF-8")?
        .trim_start_matches('\u{feff}')
        .as_bytes();
    let container = ibcmd_form_body::FormBodyContainer::parse(plain)?;
    check()?;
    let mut quotes = 0usize;
    for chunk in module.chunks(8192) {
        check()?;
        quotes = quotes
            .checked_add(chunk.iter().filter(|&&b| b == b'"').count())
            .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    }
    let size = base
        .len()
        .checked_sub(container.module_range.len())
        .and_then(|n| n.checked_add(module.len()))
        .and_then(|n| n.checked_add(quotes))
        .and_then(|n| n.checked_add(2))
        .ok_or(StorageBuildError::RetainedByteCountOverflow)?;
    let mut out = Vec::new();
    reserve(&mut out, size)?;
    append(&mut out, &base[..container.module_range.start], check)?;
    out.push(b'"');
    for chunk in module.chunks(8192) {
        check()?;
        for &byte in chunk {
            if byte == b'"' {
                out.push(byte);
            }
            out.push(byte);
        }
    }
    out.push(b'"');
    append(&mut out, &base[container.module_range.end..], check)?;
    debug_assert_eq!(out.len(), size);
    Ok(ibcmd_module_blob::deflate_raw_checked(&out, &mut || {
        check().map_err(Into::into)
    })?)
}

pub(super) fn unpack(packed: &[u8], check: &mut Check<'_>) -> Result<Vec<u8>> {
    use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding};
    let limits = ResourceLimits::for_input_bytes(packed.len() as u64);
    Ok(
        PayloadDecoder::with_policy(limits, SourceOperationPolicy::Source)
            .decode_with_check(PayloadEncoding::RawDeflate, packed, check)?
            .into_bytes(),
    )
}

pub(super) fn patch_versions(
    plain: &[u8],
    changes: &[String],
    check: &mut Check<'_>,
) -> Result<Vec<u8>> {
    Ok(
        ibcmd_module_blob::patch_versions_plain_allowing_additions_checked(
            plain,
            changes,
            true,
            &mut || check().map_err(Into::into),
        )?
        .blob,
    )
}

pub(super) fn codec_error(error: anyhow::Error) -> ibcmd_cf::overlay::OverlayCodecError {
    use crate::resource_diagnostics::{SourceResourceKind, source_resource_failure};
    use ibcmd_cf::overlay::OverlayCodecError;
    if let Some((kind, cause)) = source_resource_failure(error.as_ref()) {
        if let Some(storage) = cause.downcast_ref::<StorageBuildError>() {
            return OverlayCodecError::Storage(storage.clone());
        }
        let storage = match kind {
            SourceResourceKind::Interrupted => StorageBuildError::Interrupted(format!("{error:#}")),
            SourceResourceKind::IoOutOfMemory => StorageBuildError::AllocationFailed {
                resource: "source module frame",
                reason: format!("{error:#}"),
            },
            SourceResourceKind::Exhausted => StorageBuildError::RetainedByteCountOverflow,
        };
        return OverlayCodecError::Storage(storage);
    }
    OverlayCodecError::Message(format!("{error:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_module_normalization_and_inherited_frame_match_legacy_bytes() {
        let raw = b"\xef\xbb\xbf// first\n// second\r\n// third\n";
        let text = normalize_module_text(raw, "Module.bsl", &mut || Ok(())).unwrap();
        assert_eq!(
            text,
            super::super::module_text_from_bytes(raw, "Module.bsl").unwrap()
        );
        let base =
            ibcmd_module_blob::pack_module_blob_bytes_base_free(b"old text", Some(b"native info"))
                .unwrap()
                .blob;
        let plain = unpack(&base, &mut || Ok(())).unwrap();
        let expected = ibcmd_module_blob::pack_module_blob_bytes(&text, Some(&base), None)
            .unwrap()
            .blob;
        assert_eq!(
            pack_module_plain(&plain, text, &mut || Ok(())).unwrap(),
            expected
        );
        let error = normalize_module_text(&vec![b'x'; 65536], "Module.bsl", &mut || {
            Err(StorageBuildError::Interrupted("test".into()))
        })
        .unwrap_err();
        assert!(matches!(
            codec_error(error),
            ibcmd_cf::overlay::OverlayCodecError::Storage(StorageBuildError::Interrupted(_))
        ));
    }

    #[test]
    fn source_form_module_repack_keeps_exact_base_and_quote_escaping() {
        let base = b"{4,{7,{\"layout\"}},\"Old module\",{3,{\"picture\"},\"payload\"}}";
        let text = b"\xef\xbb\xbfProcedure Run()\r\n\tMessage(\"Hi\");\r\nEndProcedure\r\n";
        let packed = ibcmd_module_blob::deflate_raw(base).unwrap();
        let expected = super::super::pack_form_body_blob_from_module_text(&packed, text)
            .unwrap()
            .blob;
        assert_eq!(
            pack_form_plain(base, text, &mut || Ok(())).unwrap(),
            expected
        );
        assert!(pack_form_plain(b"invalid", text, &mut || Ok(())).is_err());
    }
}
