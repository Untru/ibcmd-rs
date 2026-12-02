//! Actual allocation/cancellation errors, independent of input-size policy.
use crate::mssql_extension_stage::ExtensionStageError as Error;
use sha1::{Digest, Sha1};

pub(crate) fn check() -> Result<(), Error> {
    ibcmd_cancel::check().map_err(|error| Error::Interrupted(error.to_string()))
}

pub(crate) fn reserve<T>(out: &mut Vec<T>, additional: usize, resource: &str) -> Result<(), Error> {
    out.try_reserve(additional)
        .map_err(|error| Error::Resource(format!("cannot allocate {resource}: {error}")))
}

pub(crate) fn reserve_text(
    out: &mut String,
    additional: usize,
    resource: &str,
) -> Result<(), Error> {
    out.try_reserve(additional)
        .map_err(|error| Error::Resource(format!("cannot allocate {resource}: {error}")))
}

pub(crate) fn add(left: usize, right: usize) -> Result<usize, Error> {
    left.checked_add(right)
        .ok_or_else(|| Error::Resource("owned output size overflows usize".into()))
}

pub(crate) fn mul(left: usize, right: usize) -> Result<usize, Error> {
    left.checked_mul(right)
        .ok_or_else(|| Error::Resource("owned output size overflows usize".into()))
}

pub(crate) fn sha1(bytes: &[u8]) -> Result<[u8; 20], Error> {
    let mut digest = Sha1::new();
    for chunk in bytes.chunks(8192) {
        check()?;
        digest.update(chunk);
    }
    check()?;
    Ok(digest.finalize().into())
}

/// Each block uses the existing codec, with boundaries on complete 3-byte
/// groups. The only temporary encoded String is one IO block.
pub(crate) fn append_base64(out: &mut String, bytes: &[u8]) -> Result<(), Error> {
    let groups = add(bytes.len(), 2)? / 3;
    reserve_text(out, mul(groups, 4)?, "base64 output")?;
    for chunk in bytes.chunks(6144) {
        check()?;
        out.push_str(&ibcmd_1c_text::encode_base64(chunk));
    }
    Ok(())
}

pub(crate) fn append_hex(out: &mut String, bytes: &[u8]) -> Result<(), Error> {
    append_hex_with_check(out, bytes, &mut check)
}

pub(crate) fn append_hex_with_check(
    out: &mut String,
    bytes: &[u8],
    check: &mut dyn FnMut() -> Result<(), Error>,
) -> Result<(), Error> {
    reserve_text(out, mul(bytes.len(), 2)?, "SQL binary literal")?;
    for chunk in bytes.chunks(8192) {
        check()?;
        // Reuse the existing binary literal spelling on one bounded IO block.
        out.push_str(&crate::mssql_extension_stage::encode_hex(chunk));
    }
    Ok(())
}

/// Reuses the existing lenient codec on complete 4-character groups, retaining
/// its exact padding/whitespace policy without a second whole-input copy.
pub(crate) fn decode_base64(
    input: &str,
    check: &mut dyn FnMut() -> Result<(), String>,
) -> Result<Option<Vec<u8>>, Error> {
    let mut output = Vec::new();
    let mut block = [0_u8; 8192];
    let mut used = 0;
    for (offset, byte) in input.bytes().enumerate() {
        if offset.is_multiple_of(block.len()) {
            check().map_err(Error::Interrupted)?;
        }
        if byte.is_ascii_whitespace() {
            continue;
        }
        block[used] = byte;
        used += 1;
        if used == block.len() {
            let Ok(text) = std::str::from_utf8(&block) else {
                return Ok(None);
            };
            let Some(decoded) = ibcmd_1c_text::decode_base64_mime_lenient(text) else {
                return Ok(None);
            };
            reserve(&mut output, decoded.len(), "decoded base64")?;
            output.extend_from_slice(&decoded);
            used = 0;
        }
    }
    let Ok(text) = std::str::from_utf8(&block[..used]) else {
        return Ok(None);
    };
    let Some(decoded) = ibcmd_1c_text::decode_base64_mime_lenient(text) else {
        return Ok(None);
    };
    reserve(&mut output, decoded.len(), "decoded base64")?;
    output.extend_from_slice(&decoded);
    Ok(Some(output))
}

pub(crate) struct FallibleBytes(pub Vec<u8>);

impl std::io::Write for FallibleBytes {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .try_reserve(bytes.len())
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::OutOfMemory, error))?;
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocation_overflow_is_an_error_and_hex_rendering_remains_cancellable() {
        assert!(matches!(
            reserve(&mut Vec::<u8>::new(), usize::MAX, "fixture"),
            Err(Error::Resource(_))
        ));
        let mut output = String::new();
        let mut calls = 0;
        let error = append_hex_with_check(&mut output, &[7; 32768], &mut || {
            calls += 1;
            if calls == 2 {
                Err(Error::Interrupted("controlled".into()))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert!(matches!(error, Error::Interrupted(_)));
        assert_eq!(output.len(), 8192 * 2);
    }

    #[test]
    fn block_wrappers_preserve_the_existing_base64_codec() {
        let bytes = (0..20000).map(|n| n as u8).collect::<Vec<_>>();
        let mut encoded = String::new();
        append_base64(&mut encoded, &bytes).unwrap();
        assert_eq!(encoded, ibcmd_1c_text::encode_base64(&bytes));
        let mime = encoded
            .as_bytes()
            .chunks(77)
            .map(|part| std::str::from_utf8(part).unwrap())
            .collect::<Vec<_>>()
            .join(" \r\n");
        assert_eq!(decode_base64(&mime, &mut || Ok(())).unwrap(), Some(bytes));
        for text in ["Q===AAAA====", "", "AQ==\nAg==", "invalid"] {
            assert_eq!(
                decode_base64(text, &mut || Ok(())).unwrap(),
                ibcmd_1c_text::decode_base64_mime_lenient(text)
            );
        }
    }
}
