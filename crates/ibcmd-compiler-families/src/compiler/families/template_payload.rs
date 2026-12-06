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

pub fn decode_text(blob: &[u8]) -> Result<Vec<u8>, TemplatePayloadError> {
    inflate(blob).map_err(Into::into)
}

/// Verify the raw stored text before publishing its unchanged bytes.
pub fn verify_text_source(blob: &[u8]) -> Result<(), TemplatePayloadError> {
    decode_text(blob).map(|_| ())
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

/// Verify the complete framed binary template before publication.
pub fn verify_binary_source(blob: &[u8]) -> Result<(), TemplatePayloadError> {
    decode_binary(blob).map(|_| ())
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
    fn source_text_publication_has_no_compatibility_ratio_ceiling() {
        let packed = packed(&vec![b'Z'; 2_400_000]);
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
    }
}
