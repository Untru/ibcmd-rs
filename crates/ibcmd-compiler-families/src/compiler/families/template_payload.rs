//! Pure scalar template payloads; kind/profile dispatch stays with its caller.

use std::error::Error;
use std::fmt::{self, Display, Formatter};

use std::io::{self, Read, Write};

use ibcmd_1c_text::{decode_base64_mime_lenient, platform_base64};
use ibcmd_schema::common_resource::{Base64Payload, BinaryTemplateBody};

use super::native::{
    NativeError, NativeValue, deflate_bytes, exact_list, exact_token, inflate, inflate_source,
    parse_optional_bom, parse_source_body, required_token,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TemplatePayloadError {
    Native(NativeError),
    InvalidShape(String),
}

impl Display for TemplatePayloadError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Native(error) => Display::fmt(error, formatter),
            Self::InvalidShape(reason) => formatter.write_str(reason),
        }
    }
}

impl Error for TemplatePayloadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Native(error) => Some(error),
            Self::InvalidShape(_) => None,
        }
    }
}

impl From<NativeError> for TemplatePayloadError {
    fn from(error: NativeError) -> Self {
        Self::Native(error)
    }
}

pub fn encode_text(bytes: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    deflate_bytes(bytes).map_err(Into::into)
}

fn encode_source(bytes: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    use ibcmd_cf::payload::{PayloadEncoding, encode_payload_with_policy};
    use ibcmd_core::{limits::ResourceLimits, source_policy::SourceOperationPolicy};
    encode_payload_with_policy(
        PayloadEncoding::RawDeflate,
        bytes,
        ResourceLimits::default(),
        SourceOperationPolicy::Source,
        &mut || Ok(()),
    )
    .map_err(|error| NativeError::Payload(error.to_string()).into())
}

/// Write authored text using the same wire encoding without compatibility quotas.
pub fn encode_text_source(bytes: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    let blob = encode_source(bytes)?;
    verify_text_source(&blob)?;
    Ok(blob)
}

pub fn decode_text(blob: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    inflate(blob).map_err(Into::into)
}

/// Verify the raw stored text before publishing its unchanged bytes.
pub fn verify_text_source(blob: &[u8]) -> Result<(), TemplatePayloadError> {
    use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding};
    use ibcmd_core::{limits::ResourceLimits, source_policy::SourceOperationPolicy};
    PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source)
        .verify_with_check(PayloadEncoding::RawDeflate, blob, &mut || Ok(()))
        .map_err(|error| NativeError::Payload(error.to_string()).into())
}

/// Write exactly one binary template body. Full blocks end on both a Base64
/// triplet and a native 64-character line, even on short underlying reads.
pub fn write_binary_plain(
    mut source: impl Read,
    mut size: usize,
    mut output: impl Write,
) -> io::Result<()> {
    write!(
        output,
        "\u{feff}{{{},\r\n{{#base64:",
        BinaryTemplateBody::MARKER
    )?;
    let mut block = vec![0; size.min(48 * 1024)];
    while size != 0 {
        let count = size.min(block.len());
        source.read_exact(&mut block[..count])?;
        output.write_all(platform_base64(&block[..count]).as_bytes())?;
        size -= count;
    }
    if source.read(&mut [0])? != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "binary template grew during bootstrap",
        ));
    }
    output.write_all(b"}\r\n}")
}

fn binary_plain(bytes: &[u8]) -> String {
    let mut plain = Vec::new();
    write_binary_plain(bytes, bytes.len(), &mut plain).expect("exact in-memory binary template");
    String::from_utf8(plain).expect("UTF-8 template with Base64 content")
}

pub fn encode_binary(bytes: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    deflate_bytes(binary_plain(bytes).as_bytes()).map_err(Into::into)
}

/// Write authored binary content with the exact same native wrapper.
pub fn encode_binary_source(bytes: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    let blob = encode_source(binary_plain(bytes).as_bytes())?;
    verify_binary_source(&blob)?;
    Ok(blob)
}

pub fn decode_binary(blob: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    let plain = inflate(blob)?;
    let native = parse_optional_bom(&plain)?;
    decode_base64_wrapper(binary_wrapper(&native)?, "binary Template payload")
}

fn binary_wrapper(native: &NativeValue) -> Result<&NativeValue, TemplatePayloadError> {
    let fields = exact_list(
        native,
        BinaryTemplateBody::FIELD_COUNT,
        "binary Template root",
    )?;
    exact_token(
        &fields[BinaryTemplateBody::MARKER_SLOT],
        BinaryTemplateBody::MARKER,
        "binary Template marker",
    )?;
    Ok(&fields[BinaryTemplateBody::PAYLOAD_SLOT])
}

/// Verify the complete framed binary template before publication.
pub fn verify_binary_source(blob: &[u8]) -> Result<(), TemplatePayloadError> {
    let plain = inflate_source(blob)?;
    // The scalar writer's canonical zero-byte representation has an empty
    // base64 atom. The generic native parser intentionally rejects empty atoms;
    // admit only this exact framed binary-template encoding, not empty atoms
    // in unrelated native values or alternate wrappers.
    if plain == binary_plain(&[]).as_bytes() {
        return Ok(());
    }
    let native = parse_source_body(
        &plain,
        BinaryTemplateBody::MAX_DEPTH,
        BinaryTemplateBody::MAX_NODES,
    )?;
    // The shared lexical parser validates every base64 character, padding
    // position and quartet count. The wrapper additionally binds its exact
    // marker and arity. Publication need not allocate the decoded content.
    base64_wrapper_payload(binary_wrapper(&native)?, "binary Template payload")?;
    Ok(())
}

pub fn decode_base64_wrapper(
    value: &NativeValue,
    field: &'static str,
) -> Result<Vec<u8>, TemplatePayloadError> {
    let payload = base64_wrapper_payload(value, field)?;
    decode_base64_mime_lenient(payload)
        .ok_or_else(|| TemplatePayloadError::InvalidShape(format!("{field} is invalid base64")))
}

fn base64_wrapper_payload<'a>(
    value: &'a NativeValue,
    field: &'static str,
) -> Result<&'a str, TemplatePayloadError> {
    let wrapper = exact_list(value, Base64Payload::FIELD_COUNT, field)?;
    let token = required_token(&wrapper[Base64Payload::TOKEN_SLOT], field)?;
    token
        .strip_prefix(Base64Payload::PREFIX)
        .ok_or_else(|| TemplatePayloadError::InvalidShape(format!("{field} wrapper is invalid")))
}

#[cfg(test)]
mod source_tests {
    use super::*;
    use ibcmd_cf::payload::{PayloadEncoding, encode_payload_with_policy};
    use ibcmd_core::{limits::ResourceLimits, source_policy::SourceOperationPolicy};

    fn packed(plain: &[u8]) -> Vec<u8> {
        encode_payload_with_policy(
            PayloadEncoding::RawDeflate,
            plain,
            ResourceLimits::default(),
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap()
    }

    #[test]
    fn streamed_binary_matches_native_lines_and_rejects_length_changes() {
        let bytes = (0..(48 * 1024 + 2)).map(|i| i as u8).collect::<Vec<_>>();
        for length in [0, 1, 47, 48, 49, 48 * 1024, 48 * 1024 + 1, bytes.len()] {
            let input = &bytes[..length];
            let mut plain = Vec::new();
            write_binary_plain(input, length, &mut plain).unwrap();
            let token = ibcmd_1c_text::platform_base64_token(input);
            assert_eq!(plain, format!("\u{feff}{{1,\r\n{token}\r\n}}").as_bytes());
        }
        assert!(write_binary_plain(&bytes[..], bytes.len() + 1, io::sink()).is_err());
        assert!(write_binary_plain(&bytes[..], bytes.len() - 1, io::sink()).is_err());
    }

    #[test]
    fn source_text_publication_has_no_compatibility_ratio_ceiling() {
        let bytes = vec![b'Z'; 2_400_000];
        let packed = encode_text_source(&bytes).unwrap();
        assert_eq!(inflate_source(&packed).unwrap(), bytes);
        assert!(decode_text(&packed).is_err());
        verify_text_source(&packed).unwrap();
        let mut tail = packed.clone();
        tail.push(0);
        assert!(verify_text_source(&tail).is_err());
        assert!(verify_text_source(&packed[..packed.len() - 1]).is_err());
    }

    #[test]
    fn source_binary_publication_has_no_compatibility_ratio_ceiling() {
        let plain = format!("\u{feff}{{1,{{#base64:{}}}}}", "A".repeat(2_400_000));
        let packed = packed(plain.as_bytes());
        assert!(decode_binary(&packed).is_err());
        verify_binary_source(&packed).unwrap();
        let mut tail = packed.clone();
        tail.push(0);
        assert!(verify_binary_source(&tail).is_err());
        assert!(verify_binary_source(&packed[..packed.len() - 1]).is_err());
        for malformed in [
            "{1,{#base64:AA==},0}",
            "{1,{#base64:AA=A}}",
            "{1,{{#base64:AA==}}}",
            "{1,{#base64:AA==}}{0}",
            "{1,{#base64:},0}",
            "{2,{#base64:}}",
        ] {
            assert!(
                verify_binary_source(&super::deflate_bytes(malformed.as_bytes()).unwrap()).is_err()
            );
        }
        let bytes = vec![0; 1_800_000];
        let blob = encode_binary_source(&bytes).unwrap();
        let plain = inflate_source(&blob).unwrap();
        let native = parse_source_body(
            &plain,
            BinaryTemplateBody::MAX_DEPTH,
            BinaryTemplateBody::MAX_NODES,
        )
        .unwrap();
        assert_eq!(
            decode_base64_wrapper(binary_wrapper(&native).unwrap(), "binary Template payload")
                .unwrap(),
            bytes
        );
        assert!(decode_binary(&blob).is_err());
    }

    #[test]
    fn authored_scalar_encoding_matches_compatibility_for_small_bodies() {
        for bytes in [b"".as_slice(), b"\xef\xbb\xbftext\0\xff", &[0; 48]] {
            assert_eq!(
                encode_text_source(bytes).unwrap(),
                encode_text(bytes).unwrap()
            );
            assert_eq!(
                encode_binary_source(bytes).unwrap(),
                encode_binary(bytes).unwrap()
            );
        }
        let empty = encode_binary_source(&[]).unwrap();
        assert_eq!(
            inflate_source(&empty).unwrap(),
            b"\xef\xbb\xbf{1,\r\n{#base64:}\r\n}"
        );
        assert!(decode_binary(&empty).is_err());
    }
}
