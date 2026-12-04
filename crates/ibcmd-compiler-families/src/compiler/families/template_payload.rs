//! Pure scalar template payloads; kind/profile dispatch stays with its caller.

use std::error::Error;
use std::fmt::{self, Display, Formatter};

use ibcmd_1c_text::{decode_base64_mime_lenient, platform_base64_token};
use ibcmd_schema::common_resource::{Base64Payload, BinaryTemplateBody};

use super::native::{
    NativeError, NativeValue, deflate_bytes, exact_list, exact_token, inflate, parse_optional_bom,
    required_token,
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

/// The same native raw text codec, checked against the complete authored
/// plaintext, without a compatibility ratio or byte quota.
pub fn encode_text_source(
    bytes: &[u8],
    check: &mut dyn FnMut() -> Result<(), ibcmd_core::storage::StorageBuildError>,
) -> anyhow::Result<Vec<u8>> {
    use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding, encode_payload_with_policy};
    use ibcmd_core::{limits::ResourceLimits, source_policy::SourceOperationPolicy};
    let limits = ResourceLimits::default();
    let policy = SourceOperationPolicy::Source;
    let blob =
        encode_payload_with_policy(PayloadEncoding::RawDeflate, bytes, limits, policy, check)?;
    PayloadDecoder::with_policy(limits, policy).verify_exact_with_check(
        PayloadEncoding::RawDeflate,
        &blob,
        bytes,
        check,
    )?;
    Ok(blob)
}

pub fn decode_text(blob: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    inflate(blob).map_err(Into::into)
}

/// Retained raw template rows are complete streams, not a standalone
/// compatibility decode. Keep the typed cancellation/allocation cause.
pub fn decode_text_source(
    blob: &[u8],
    check: &mut dyn FnMut() -> Result<(), ibcmd_core::storage::StorageBuildError>,
) -> Result<Vec<u8>, ibcmd_cf::payload::PayloadDecodeError> {
    use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding};
    use ibcmd_core::{limits::ResourceLimits, source_policy::SourceOperationPolicy};
    PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source)
        .decode_with_check(PayloadEncoding::RawDeflate, blob, check)
        .map(|payload| payload.into_bytes())
}

/// A caller using the historical native raw-DEFLATE writer can verify its
/// exact output without a second decoded allocation or a compatibility quota.
pub fn verify_exact_text_source(
    blob: &[u8],
    expected: &[u8],
    check: &mut dyn FnMut() -> Result<(), ibcmd_core::storage::StorageBuildError>,
) -> Result<(), ibcmd_cf::payload::PayloadDecodeError> {
    use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding};
    use ibcmd_core::{limits::ResourceLimits, source_policy::SourceOperationPolicy};
    PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source)
        .verify_exact_with_check(PayloadEncoding::RawDeflate, blob, expected, check)
}

/// A database publication only needs to prove the entire existing raw text
/// stream before retaining its packed bytes. Reuse the same complete codec
/// without allocating decoded text or selecting a standalone quota.
pub fn verify_text_source(
    blob: &[u8],
    check: &mut dyn FnMut() -> Result<(), ibcmd_core::storage::StorageBuildError>,
) -> Result<(), ibcmd_cf::payload::PayloadDecodeError> {
    use ibcmd_cf::payload::{PayloadDecoder, PayloadEncoding};
    use ibcmd_core::{limits::ResourceLimits, source_policy::SourceOperationPolicy};
    PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source)
        .verify_with_check(PayloadEncoding::RawDeflate, blob, check)
}

pub fn encode_binary(bytes: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    let plain = format!(
        "\u{feff}{{{},\r\n{}\r\n}}",
        BinaryTemplateBody::MARKER,
        platform_base64_token(bytes)
    );
    deflate_bytes(plain.as_bytes()).map_err(Into::into)
}

pub fn decode_binary(blob: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    let plain = inflate(blob)?;
    let native = parse_optional_bom(&plain)?;
    let fields = exact_list(
        &native,
        BinaryTemplateBody::FIELD_COUNT,
        "binary Template root",
    )?;
    exact_token(
        &fields[BinaryTemplateBody::MARKER_SLOT],
        BinaryTemplateBody::MARKER,
        "binary Template marker",
    )?;
    decode_base64_wrapper(
        &fields[BinaryTemplateBody::PAYLOAD_SLOT],
        "binary Template payload",
    )
}

pub fn decode_base64_wrapper(
    value: &NativeValue,
    field: &'static str,
) -> Result<Vec<u8>, TemplatePayloadError> {
    let wrapper = exact_list(value, Base64Payload::FIELD_COUNT, field)?;
    let token = required_token(&wrapper[Base64Payload::TOKEN_SLOT], field)?;
    let payload = token
        .strip_prefix(Base64Payload::PREFIX)
        .ok_or_else(|| TemplatePayloadError::InvalidShape(format!("{field} wrapper is invalid")))?;
    decode_base64_mime_lenient(payload)
        .ok_or_else(|| TemplatePayloadError::InvalidShape(format!("{field} is invalid base64")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_core::storage::StorageBuildError;

    #[test]
    fn complete_source_text_verification_retains_strict_stream_errors() {
        let mut plain = vec![b'Z'; 2_430_003];
        plain[..3].copy_from_slice(b"\xef\xbb\xbf");
        let packed = encode_text_source(&plain, &mut || Ok(())).unwrap();
        assert!(
            decode_text(&packed).is_err(),
            "bounded compatibility ratio remains"
        );
        verify_text_source(&packed, &mut || Ok(())).unwrap();
        assert!(verify_text_source(&packed[..packed.len() - 1], &mut || Ok(())).is_err());
        let mut trailing = packed.clone();
        trailing.push(0);
        assert!(verify_text_source(&trailing, &mut || Ok(())).is_err());
        assert!(matches!(
            verify_text_source(&packed, &mut || Err(StorageBuildError::Interrupted("cancelled".into()))),
            Err(ibcmd_cf::payload::PayloadDecodeError::Storage(StorageBuildError::Interrupted(message))) if message == "cancelled"
        ));
    }
}
