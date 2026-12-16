//! Strict bounded decoding for CF entry payloads.
//!
//! Raw DEFLATE is decoded with the low-level streaming API so `StreamEnd`,
//! complete input consumption, aggregate byte budgets, and compression ratio
//! are all verified before bytes are accepted.

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::io::BufRead;

use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use ibcmd_core::limits::{
    ResourceBudget, ResourceLimitError, ResourceLimits, ensure_compression_ratio,
};
use ibcmd_core::{source_policy::SourceOperationPolicy, storage::StorageBuildError};

const CODEC_BUFFER_BYTES: usize = 16 * 1024;

/// Storage encoding declared by one CF payload entry.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum PayloadEncoding {
    /// Bytes are stored verbatim.
    Stored,
    /// Bytes are one complete raw RFC 1951 DEFLATE stream.
    RawDeflate,
}

/// Decoded payload bytes paired with their verified storage encoding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedPayload {
    encoding: PayloadEncoding,
    bytes: Vec<u8>,
}

impl DecodedPayload {
    pub const fn encoding(&self) -> PayloadEncoding {
        self.encoding
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// Stateful decoder that enforces aggregate archive limits.
#[derive(Clone, Debug)]
pub struct PayloadDecoder {
    budget: ResourceBudget,
}

impl PayloadDecoder {
    /// Explicitly selects the source operation policy without inferring it.
    pub const fn with_policy(limits: ResourceLimits, policy: SourceOperationPolicy) -> Self {
        Self {
            budget: ResourceBudget::with_policy(limits, policy),
        }
    }

    /// Checks cooperative cancellation while validating a complete payload.
    pub fn decode_with_check(
        &mut self,
        encoding: PayloadEncoding,
        input: &[u8],
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<DecodedPayload, PayloadDecodeError> {
        let policy = self.budget.policy();
        let initial = match encoding {
            PayloadEncoding::Stored if policy == SourceOperationPolicy::Bounded => input.len(),
            PayloadEncoding::Stored => input.len().min(CODEC_BUFFER_BYTES),
            PayloadEncoding::RawDeflate => input.len().saturating_mul(2).min(CODEC_BUFFER_BYTES),
        };
        let mut bytes = Vec::new();
        let mut initialized = false;
        self.decode_to(encoding, input, check, &mut |chunk| {
            if !initialized {
                if policy == SourceOperationPolicy::Bounded {
                    bytes = Vec::with_capacity(initial);
                } else {
                    bytes
                        .try_reserve_exact(initial)
                        .map_err(payload_allocation)?;
                }
                initialized = true;
            }
            if policy == SourceOperationPolicy::Source {
                bytes.try_reserve(chunk.len()).map_err(payload_allocation)?;
            }
            bytes.extend_from_slice(chunk);
            Ok(())
        })?;
        Ok(DecodedPayload { encoding, bytes })
    }

    /// Verifies a complete stream without publishing a decoded payload.
    pub fn verify_with_check(
        &mut self,
        encoding: PayloadEncoding,
        input: &[u8],
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<(), PayloadDecodeError> {
        self.decode_to(encoding, input, check, &mut |_| Ok(()))
            .map(|_| ())
    }

    /// Verifies decoded bytes against authored bytes without allocating a
    /// second complete plaintext buffer. Accounting is committed only when
    /// the entire stream matches.
    pub fn verify_exact_with_check(
        &mut self,
        encoding: PayloadEncoding,
        input: &[u8],
        expected: &[u8],
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    ) -> Result<(), PayloadDecodeError> {
        let mut candidate = Self {
            budget: self.budget.clone(),
        };
        let mut remaining = expected;
        candidate.decode_to(encoding, input, check, &mut |chunk| {
            remaining = remaining
                .strip_prefix(chunk)
                .ok_or(PayloadDecodeError::PlaintextMismatch)?;
            Ok(())
        })?;
        if !remaining.is_empty() {
            return Err(PayloadDecodeError::PlaintextMismatch);
        }
        self.budget = candidate.budget;
        Ok(())
    }

    pub const fn new(limits: ResourceLimits) -> Self {
        Self {
            budget: ResourceBudget::new(limits),
        }
    }

    pub const fn budget(&self) -> &ResourceBudget {
        &self.budget
    }

    pub fn enter_container(&mut self) -> Result<(), PayloadDecodeError> {
        self.budget.enter_container().map_err(Into::into)
    }

    pub fn leave_container(&mut self) -> Result<(), PayloadDecodeError> {
        self.budget.leave_container().map_err(Into::into)
    }

    /// Decodes one payload and commits accounting only after full validation.
    pub fn decode(
        &mut self,
        encoding: PayloadEncoding,
        input: &[u8],
    ) -> Result<DecodedPayload, PayloadDecodeError> {
        self.decode_with_check(encoding, input, &mut || Ok(()))
    }

    /// Check a page-backed payload without retaining the compressed or
    /// expanded bytes. Share the same budget with the editable entries.
    pub(crate) fn verify_raw_reader(
        &mut self,
        input: impl BufRead,
        encoded: u64,
    ) -> Result<(), PayloadDecodeError> {
        self.budget.clone().record_payload(encoded, 0, false)?;
        let decoded = decode_raw_deflate(
            input,
            encoded,
            self.budget.decoded_bytes(),
            self.budget.limits(),
            self.budget.policy(),
            &mut || Ok(()),
            &mut |_| Ok(()),
        )?;
        self.budget.record_payload(encoded, decoded, true)?;
        Ok(())
    }

    fn decode_to(
        &mut self,
        encoding: PayloadEncoding,
        input: &[u8],
        check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
        accept: &mut impl FnMut(&[u8]) -> Result<(), PayloadDecodeError>,
    ) -> Result<u64, PayloadDecodeError> {
        check().map_err(PayloadDecodeError::Storage)?;
        let encoded = u64::try_from(input.len()).map_err(|_| {
            PayloadDecodeError::Limit(ResourceLimitError::EncodedBytesExceeded {
                maximum: self.budget.limits().max_encoded_bytes(),
                actual: u64::MAX,
            })
        })?;

        // Check entry count and encoded aggregate before doing codec work. The
        // clone preserves atomic accounting if decoding later fails.
        let mut candidate = self.budget.clone();
        candidate.record_payload(encoded, 0, false)?;

        let policy = self.budget.policy();
        let decoded = match encoding {
            PayloadEncoding::Stored => {
                if policy == SourceOperationPolicy::Bounded
                    && encoded > self.budget.remaining_decoded_bytes()
                {
                    return Err(ResourceLimitError::DecodedBytesExceeded {
                        maximum: self.budget.limits().max_decoded_bytes(),
                        actual: self.budget.decoded_bytes().saturating_add(encoded),
                    }
                    .into());
                }
                accept(&[])?;
                for chunk in input.chunks(CODEC_BUFFER_BYTES) {
                    check().map_err(PayloadDecodeError::Storage)?;
                    accept(chunk)?;
                }
                encoded
            }
            PayloadEncoding::RawDeflate => {
                accept(&[])?;
                decode_raw_deflate(
                    input,
                    encoded,
                    self.budget.decoded_bytes(),
                    self.budget.limits(),
                    policy,
                    check,
                    accept,
                )?
            }
        };

        // Rebuild from the original budget because the preflight candidate
        // already counted the entry with zero decoded bytes.
        let mut committed = self.budget.clone();
        committed.record_payload(encoded, decoded, encoding == PayloadEncoding::RawDeflate)?;
        check().map_err(PayloadDecodeError::Storage)?;
        self.budget = committed;
        Ok(decoded)
    }
}

fn payload_allocation(error: std::collections::TryReserveError) -> PayloadDecodeError {
    PayloadDecodeError::Storage(StorageBuildError::AllocationFailed {
        resource: "CF decoded payload",
        reason: error.to_string(),
    })
}

/// Decodes exactly one payload with a fresh budget.
pub fn decode_payload(
    encoding: PayloadEncoding,
    input: &[u8],
    limits: ResourceLimits,
) -> Result<DecodedPayload, PayloadDecodeError> {
    PayloadDecoder::new(limits).decode(encoding, input)
}

/// Encodes one payload without exceeding the same per-container byte limits.
pub fn encode_payload(
    encoding: PayloadEncoding,
    input: &[u8],
    limits: ResourceLimits,
) -> Result<Vec<u8>, PayloadEncodeError> {
    encode_payload_with_policy(
        encoding,
        input,
        limits,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

/// Encodes using the existing wire codec, with explicit authored-source
/// accounting and cancellation rather than implicit compatibility quotas.
pub fn encode_payload_with_policy(
    encoding: PayloadEncoding,
    input: &[u8],
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>, PayloadEncodeError> {
    check().map_err(PayloadEncodeError::Storage)?;
    let decoded = u64::try_from(input.len()).map_err(|_| {
        PayloadEncodeError::Limit(ResourceLimitError::DecodedBytesExceeded {
            maximum: limits.max_decoded_bytes(),
            actual: u64::MAX,
        })
    })?;
    if policy == SourceOperationPolicy::Bounded && decoded > limits.max_decoded_bytes() {
        return Err(ResourceLimitError::DecodedBytesExceeded {
            maximum: limits.max_decoded_bytes(),
            actual: decoded,
        }
        .into());
    }
    match encoding {
        PayloadEncoding::Stored => {
            if policy == SourceOperationPolicy::Bounded && decoded > limits.max_encoded_bytes() {
                return Err(ResourceLimitError::EncodedBytesExceeded {
                    maximum: limits.max_encoded_bytes(),
                    actual: decoded,
                }
                .into());
            }
            if policy == SourceOperationPolicy::Bounded {
                return Ok(input.to_vec());
            }
            let mut output = Vec::new();
            reserve_encode(&mut output, input.len(), policy)?;
            for chunk in input.chunks(CODEC_BUFFER_BYTES) {
                check().map_err(PayloadEncodeError::Storage)?;
                output.extend_from_slice(chunk);
            }
            check().map_err(PayloadEncodeError::Storage)?;
            Ok(output)
        }
        PayloadEncoding::RawDeflate => {
            encode_raw_deflate(input, limits.max_encoded_bytes(), policy, check)
        }
    }
}

/// Inflates one payload while charging it against the *aggregate* decoded
/// budget.
///
/// `already_decoded` is what the surrounding traversal has decoded so far and
/// `maximum_decoded` is the configured aggregate ceiling, not the leftover
/// budget. Reporting the leftover as `maximum` used to make the diagnostic
/// claim a limit the operator never configured, which is actively misleading in
/// a report; both numbers below are now the ones the reader can act on.
fn decode_raw_deflate(
    mut input: impl BufRead,
    encoded: u64,
    already_decoded: u64,
    limits: ResourceLimits,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
    accept: &mut impl FnMut(&[u8]) -> Result<(), PayloadDecodeError>,
) -> Result<u64, PayloadDecodeError> {
    let mut inflater = Decompress::new(false);
    let mut buffer = [0_u8; CODEC_BUFFER_BYTES];

    loop {
        check().map_err(PayloadDecodeError::Storage)?;
        let before_in = inflater.total_in();
        let before_out = inflater.total_out();
        let status = inflater
            // `Finish` asks zlib to complete the stream within this output
            // buffer. For a valid stream whose expanded data crosses our
            // bounded buffer, that can make zlib reject the next chunk before
            // it reaches StreamEnd. `None` preserves streaming semantics; the
            // explicit StreamEnd and full-input checks below remain the strict
            // completion gate.
            .decompress(
                input
                    .fill_buf()
                    .map_err(|error| PayloadDecodeError::InvalidDeflate(error.to_string()))?,
                &mut buffer,
                FlushDecompress::None,
            )
            .map_err(|error| PayloadDecodeError::InvalidDeflate(error.to_string()))?;
        let consumed = usize::try_from(inflater.total_in() - before_in)
            .map_err(|_| PayloadDecodeError::CounterOverflow)?;
        let produced = usize::try_from(inflater.total_out() - before_out)
            .map_err(|_| PayloadDecodeError::CounterOverflow)?;
        input.consume(consumed);

        let decoded_total = inflater.total_out();
        let aggregate_decoded = already_decoded
            .checked_add(decoded_total)
            .ok_or(PayloadDecodeError::CounterOverflow)?;
        if policy == SourceOperationPolicy::Bounded
            && aggregate_decoded > limits.max_decoded_bytes()
        {
            return Err(ResourceLimitError::DecodedBytesExceeded {
                maximum: limits.max_decoded_bytes(),
                actual: aggregate_decoded,
            }
            .into());
        }
        if policy == SourceOperationPolicy::Bounded {
            ensure_compression_ratio(encoded, decoded_total, limits.max_compression_ratio())?;
        }
        accept(&buffer[..produced])?;

        match status {
            Status::StreamEnd => {
                if inflater.total_in() != encoded {
                    let trailing = encoded
                        .checked_sub(inflater.total_in())
                        .ok_or(PayloadDecodeError::CounterOverflow)?;
                    return Err(PayloadDecodeError::TrailingBytes {
                        trailing: usize::try_from(trailing)
                            .map_err(|_| PayloadDecodeError::CounterOverflow)?,
                    });
                }
                return Ok(decoded_total);
            }
            Status::Ok | Status::BufError => {
                if consumed == 0 && produced == 0 {
                    return Err(PayloadDecodeError::TruncatedDeflate);
                }
            }
        }
    }
}

fn reserve_encode(
    output: &mut Vec<u8>,
    count: usize,
    policy: SourceOperationPolicy,
) -> Result<(), PayloadEncodeError> {
    if policy == SourceOperationPolicy::Source {
        output.try_reserve(count).map_err(|error| {
            PayloadEncodeError::Storage(StorageBuildError::AllocationFailed {
                resource: "CF payload encoder output",
                reason: error.to_string(),
            })
        })?;
    } else {
        output.reserve(count);
    }
    Ok(())
}

fn encode_raw_deflate(
    input: &[u8],
    maximum_encoded: u64,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>, PayloadEncodeError> {
    let mut deflater = Compress::new(Compression::default(), false);
    let mut output = Vec::new();
    reserve_encode(&mut output, input.len().min(CODEC_BUFFER_BYTES), policy)?;
    let mut input_offset = 0usize;
    let mut buffer = [0_u8; CODEC_BUFFER_BYTES];

    loop {
        check().map_err(PayloadEncodeError::Storage)?;
        let before_in = deflater.total_in();
        let before_out = deflater.total_out();
        let status = deflater
            .compress(&input[input_offset..], &mut buffer, FlushCompress::Finish)
            .map_err(|error| PayloadEncodeError::Deflate(error.to_string()))?;
        let consumed = usize::try_from(deflater.total_in() - before_in)
            .map_err(|_| PayloadEncodeError::CounterOverflow)?;
        let produced = usize::try_from(deflater.total_out() - before_out)
            .map_err(|_| PayloadEncodeError::CounterOverflow)?;
        input_offset = input_offset
            .checked_add(consumed)
            .ok_or(PayloadEncodeError::CounterOverflow)?;

        if policy == SourceOperationPolicy::Bounded && deflater.total_out() > maximum_encoded {
            return Err(ResourceLimitError::EncodedBytesExceeded {
                maximum: maximum_encoded,
                actual: deflater.total_out(),
            }
            .into());
        }
        reserve_encode(&mut output, produced, policy)?;
        output.extend_from_slice(&buffer[..produced]);
        match status {
            Status::StreamEnd => {
                check().map_err(PayloadEncodeError::Storage)?;
                return Ok(output);
            }
            Status::Ok | Status::BufError => {
                if consumed == 0 && produced == 0 {
                    return Err(PayloadEncodeError::StalledDeflate);
                }
            }
        }
    }
}

#[derive(Debug)]
pub enum PayloadDecodeError {
    Storage(StorageBuildError),
    Limit(ResourceLimitError),
    InvalidDeflate(String),
    TruncatedDeflate,
    TrailingBytes { trailing: usize },
    CounterOverflow,
    PlaintextMismatch,
}

impl Display for PayloadDecodeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(source) => Display::fmt(source, formatter),
            Self::Limit(source) => {
                write!(formatter, "payload resource limit rejected input: {source}")
            }
            Self::InvalidDeflate(reason) => {
                write!(formatter, "invalid raw DEFLATE payload: {reason}")
            }
            Self::TruncatedDeflate => {
                write!(formatter, "raw DEFLATE payload ended before StreamEnd")
            }
            Self::TrailingBytes { trailing } => write!(
                formatter,
                "raw DEFLATE payload has {trailing} trailing byte(s) after StreamEnd"
            ),
            Self::CounterOverflow => write!(formatter, "payload codec byte counter overflow"),
            Self::PlaintextMismatch => {
                write!(formatter, "decoded payload differs from authored bytes")
            }
        }
    }
}

impl Error for PayloadDecodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Storage(source) => Some(source),
            Self::Limit(source) => Some(source),
            _ => None,
        }
    }
}

impl From<ResourceLimitError> for PayloadDecodeError {
    fn from(source: ResourceLimitError) -> Self {
        Self::Limit(source)
    }
}

#[derive(Debug)]
pub enum PayloadEncodeError {
    Storage(StorageBuildError),
    Limit(ResourceLimitError),
    Deflate(String),
    StalledDeflate,
    CounterOverflow,
}

impl Display for PayloadEncodeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(source) => Display::fmt(source, formatter),
            Self::Limit(source) => write!(
                formatter,
                "payload resource limit rejected output: {source}"
            ),
            Self::Deflate(reason) => write!(formatter, "failed to raw-deflate payload: {reason}"),
            Self::StalledDeflate => write!(formatter, "raw DEFLATE encoder made no progress"),
            Self::CounterOverflow => write!(formatter, "payload codec byte counter overflow"),
        }
    }
}

impl Error for PayloadEncodeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Storage(source) => Some(source),
            Self::Limit(source) => Some(source),
            _ => None,
        }
    }
}

impl From<ResourceLimitError> for PayloadEncodeError {
    fn from(source: ResourceLimitError) -> Self {
        Self::Limit(source)
    }
}

#[cfg(test)]
mod tests {
    use ibcmd_core::limits::DEFAULT_MAX_COMPRESSION_RATIO;

    use super::*;

    #[test]
    fn source_encoder_keeps_wire_bytes_and_exact_verification_is_transactional() {
        let limits = ResourceLimits::default();
        let mut random = 0x1f2b_35d4_u32;
        let mixed = (0..97_531)
            .map(|_| {
                random ^= random << 13;
                random ^= random >> 17;
                random ^= random << 5;
                random as u8
            })
            .collect::<Vec<_>>();
        for plain in [
            &b""[..],
            b"\xef\xbb\xbftext\r\n",
            mixed.as_slice(),
            &vec![b'Z'; 90_000],
        ] {
            let bounded = encode_payload(PayloadEncoding::RawDeflate, plain, limits).unwrap();
            let source = encode_payload_with_policy(
                PayloadEncoding::RawDeflate,
                plain,
                limits,
                SourceOperationPolicy::Source,
                &mut || Ok(()),
            )
            .unwrap();
            assert_eq!(source, bounded);
            let mut exact = PayloadDecoder::with_policy(limits, SourceOperationPolicy::Source);
            let mut wrong = plain.to_vec();
            wrong.push(1);
            assert!(matches!(
                exact.verify_exact_with_check(
                    PayloadEncoding::RawDeflate,
                    &source,
                    &wrong,
                    &mut || Ok(())
                ),
                Err(PayloadDecodeError::PlaintextMismatch)
            ));
            assert_eq!(exact.budget().decoded_bytes(), 0);
            exact
                .verify_exact_with_check(
                    PayloadEncoding::RawDeflate,
                    &source,
                    plain,
                    &mut || Ok(()),
                )
                .unwrap();
            assert_eq!(exact.budget().decoded_bytes(), plain.len() as u64);
        }
        let mut checks = 0;
        let cancelled = encode_payload_with_policy(
            PayloadEncoding::RawDeflate,
            &mixed,
            limits,
            SourceOperationPolicy::Source,
            &mut || {
                checks += 1;
                if checks > 2 {
                    Err(StorageBuildError::Interrupted("test".into()))
                } else {
                    Ok(())
                }
            },
        );
        assert!(matches!(
            cancelled,
            Err(PayloadEncodeError::Storage(StorageBuildError::Interrupted(
                _
            )))
        ));
    }

    #[test]
    fn source_verification_accepts_complete_stream_above_implicit_ratio_quota() {
        let plain = vec![b'x'; 2 * 1024 * 1024];
        let packed = encode_payload(
            PayloadEncoding::RawDeflate,
            &plain,
            ResourceLimits::default(),
        )
        .unwrap();
        assert!(plain.len() > packed.len() * 200);
        let mut bounded = PayloadDecoder::new(ResourceLimits::default());
        assert!(matches!(
            bounded.decode(PayloadEncoding::RawDeflate, &packed),
            Err(PayloadDecodeError::Limit(
                ResourceLimitError::CompressionRatioExceeded { .. }
            ))
        ));
        let mut source =
            PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source);
        source
            .verify_with_check(PayloadEncoding::RawDeflate, &packed, &mut || Ok(()))
            .unwrap();
        assert_eq!(source.budget().decoded_bytes(), plain.len() as u64);
        assert_eq!(source.budget().encoded_bytes(), packed.len() as u64);
        assert_eq!(source.budget().entries(), 1);
    }

    #[test]
    fn source_stream_refusals_and_cancellation_preserve_accounting() {
        let bytes = vec![b'x'; 2 * 1024 * 1024];
        let packed = encode_payload(
            PayloadEncoding::RawDeflate,
            &bytes,
            ResourceLimits::default(),
        )
        .unwrap();
        let make = || {
            PayloadDecoder::with_policy(ResourceLimits::default(), SourceOperationPolicy::Source)
        };
        let mut healthy = make();
        let mut checks = 0;
        healthy
            .verify_with_check(PayloadEncoding::RawDeflate, &packed, &mut || {
                checks += 1;
                Ok(())
            })
            .unwrap();
        assert!(checks > 2);
        for stop in [1, checks / 2, checks] {
            let mut decoder = make();
            let before = decoder.budget().clone();
            let mut calls = 0;
            let result =
                decoder.verify_with_check(PayloadEncoding::RawDeflate, &packed, &mut || {
                    calls += 1;
                    if calls >= stop {
                        Err(StorageBuildError::Interrupted("stream cancelled".into()))
                    } else {
                        Ok(())
                    }
                });
            assert!(matches!(
                result,
                Err(PayloadDecodeError::Storage(StorageBuildError::Interrupted(
                    _
                )))
            ));
            assert_eq!(decoder.budget(), &before);
        }
        let mut trailing = packed.clone();
        trailing.push(0);
        for corrupt in [
            trailing,
            packed[..packed.len() - 1].to_vec(),
            b"not DEFLATE".to_vec(),
        ] {
            let mut decoder = make();
            let before = decoder.budget().clone();
            assert!(
                decoder
                    .verify_with_check(PayloadEncoding::RawDeflate, &corrupt, &mut || Ok(()))
                    .is_err()
            );
            assert_eq!(decoder.budget(), &before);
        }
        let mut decoded = make();
        assert_eq!(
            decoded
                .decode_with_check(PayloadEncoding::RawDeflate, &packed, &mut || Ok(()))
                .unwrap()
                .bytes(),
            &bytes
        );
    }

    fn limits(decoded: u64, ratio: u64) -> ResourceLimits {
        ResourceLimits::new(2, 2, 1_048_576, decoded, ratio).unwrap()
    }

    #[test]
    fn stored_and_raw_deflate_roundtrip() {
        let input = b"standalone CF payload\r\nwith binary \0 bytes";
        for encoding in [PayloadEncoding::Stored, PayloadEncoding::RawDeflate] {
            let encoded = encode_payload(encoding, input, limits(1_048_576, 200)).unwrap();
            let decoded = decode_payload(encoding, &encoded, limits(1_048_576, 200)).unwrap();
            assert_eq!(decoded.encoding(), encoding);
            assert_eq!(decoded.bytes(), input);
        }
    }

    #[test]
    fn raw_deflate_stream_larger_than_codec_buffer_reaches_stream_end() {
        // Deterministic high-entropy bytes force several 16 KiB output-buffer
        // iterations without embedding any application payload.
        let mut state = 0x1234_5678_u32;
        let input: Vec<u8> = (0..(CODEC_BUFFER_BYTES * 3 + 17))
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect();
        let encoded =
            encode_payload(PayloadEncoding::RawDeflate, &input, limits(128 * 1024, 200)).unwrap();
        let decoded = decode_payload(
            PayloadEncoding::RawDeflate,
            &encoded,
            limits(128 * 1024, 200),
        )
        .unwrap();
        assert_eq!(decoded.bytes(), input);
    }

    #[test]
    fn streamed_payloads_share_the_decoded_budget_and_require_exact_end() {
        let limits = ResourceLimits::new(4, 8, 1024, 10, 200).unwrap();
        let data = encode_payload(PayloadEncoding::RawDeflate, b"123456", limits).unwrap();
        let mut decoder = PayloadDecoder::new(limits);
        let verify = |decoder: &mut PayloadDecoder, bytes: &[u8]| {
            decoder.verify_raw_reader(
                std::io::BufReader::with_capacity(2, bytes),
                bytes.len() as u64,
            )
        };
        let mut trailing = data.clone();
        trailing.extend_from_slice(b"junk");
        assert!(matches!(
            verify(&mut decoder, &trailing),
            Err(PayloadDecodeError::TrailingBytes { trailing: 4 })
        ));
        assert!(verify(&mut decoder, &data[..data.len() - 1]).is_err());
        assert_eq!(decoder.budget().decoded_bytes(), 0);
        verify(&mut decoder, &data).unwrap();
        assert_eq!(decoder.budget().decoded_bytes(), 6);
        assert!(matches!(
            decoder.decode(PayloadEncoding::RawDeflate, &data),
            Err(PayloadDecodeError::Limit(
                ResourceLimitError::DecodedBytesExceeded {
                    maximum: 10,
                    actual: 12
                }
            ))
        ));
        assert_eq!(decoder.budget().decoded_bytes(), 6);
    }

    #[test]
    fn raw_deflate_requires_stream_end_and_full_input_consumption() {
        let encoded = encode_payload(
            PayloadEncoding::RawDeflate,
            b"complete",
            limits(1_048_576, 200),
        )
        .unwrap();

        let truncated = &encoded[..encoded.len() - 1];
        assert!(matches!(
            decode_payload(
                PayloadEncoding::RawDeflate,
                truncated,
                limits(1_048_576, 200)
            ),
            Err(PayloadDecodeError::TruncatedDeflate) | Err(PayloadDecodeError::InvalidDeflate(_))
        ));

        let mut trailing = encoded;
        trailing.extend_from_slice(b"junk");
        assert!(matches!(
            decode_payload(
                PayloadEncoding::RawDeflate,
                &trailing,
                limits(1_048_576, 200)
            ),
            Err(PayloadDecodeError::TrailingBytes { trailing: 4 })
        ));
    }

    #[test]
    fn decompression_bomb_is_rejected_by_bytes_or_ratio() {
        let expanded = vec![b'A'; 256 * 1024];
        let encoded = encode_payload(
            PayloadEncoding::RawDeflate,
            &expanded,
            limits(512 * 1024, 10_000),
        )
        .unwrap();
        let error =
            decode_payload(PayloadEncoding::RawDeflate, &encoded, limits(4 * 1024, 8)).unwrap_err();
        assert!(matches!(
            error,
            PayloadDecodeError::Limit(ResourceLimitError::DecodedBytesExceeded { .. })
                | PayloadDecodeError::Limit(ResourceLimitError::CompressionRatioExceeded { .. })
        ));
    }

    #[test]
    fn input_derived_budgets_still_reject_a_deflate_bomb() {
        // Eight mebibytes of one repeated byte deflate to a few kibibytes: an
        // expansion far past the per-payload ratio that defines a bomb.
        let expanded = vec![0_u8; 8 * 1_048_576];
        let seed = ResourceLimits::for_input_bytes(8 * 1_048_576);
        let encoded = encode_payload(PayloadEncoding::RawDeflate, &expanded, seed).unwrap();
        let encoded_len = u64::try_from(encoded.len()).unwrap();
        let decoded_len = u64::try_from(expanded.len()).unwrap();
        assert!(
            decoded_len > encoded_len.saturating_mul(DEFAULT_MAX_COMPRESSION_RATIO),
            "fixture must actually exceed the ratio guard"
        );

        // Budgets derived from the hostile input's own size are the ones a CLI
        // run would use, and they do not relax the ratio guard one bit.
        let derived = ResourceLimits::for_input_bytes(encoded_len);
        assert!(
            derived.max_decoded_bytes() >= decoded_len,
            "aggregate budget alone would allow it"
        );
        let error = decode_payload(PayloadEncoding::RawDeflate, &encoded, derived).unwrap_err();
        assert!(matches!(
            error,
            PayloadDecodeError::Limit(ResourceLimitError::CompressionRatioExceeded {
                maximum: DEFAULT_MAX_COMPRESSION_RATIO,
                ..
            })
        ));

        // Same verdict at the largest budgets the derivation can ever produce.
        let unbounded = ResourceLimits::for_input_bytes(u64::MAX);
        assert!(matches!(
            decode_payload(PayloadEncoding::RawDeflate, &encoded, unbounded).unwrap_err(),
            PayloadDecodeError::Limit(ResourceLimitError::CompressionRatioExceeded { .. })
        ));
    }

    #[test]
    fn decoded_budget_diagnostic_names_the_configured_limit() {
        // A 64-byte pattern repeated to 3 KiB compresses well enough to fit the
        // budget once but not twice, and stays far under the ratio guard.
        let pattern: Vec<u8> = (0..64_u16).map(|value| (value * 7 % 251) as u8).collect();
        let block: Vec<u8> = pattern.iter().copied().cycle().take(3_072).collect();
        let configured_decoded = 4_096;
        let limits = ResourceLimits::new(2, 8, 1_048_576, configured_decoded, 200).unwrap();
        let encoded = encode_payload(PayloadEncoding::RawDeflate, &block, limits).unwrap();

        let mut decoder = PayloadDecoder::new(limits);
        decoder
            .decode(PayloadEncoding::RawDeflate, &encoded)
            .unwrap();
        let remaining = decoder.budget().remaining_decoded_bytes();
        let error = decoder
            .decode(PayloadEncoding::RawDeflate, &encoded)
            .unwrap_err();

        // The diagnostic must name the limit the operator configured and the
        // aggregate total that crossed it, never the leftover budget.
        match error {
            PayloadDecodeError::Limit(ResourceLimitError::DecodedBytesExceeded {
                maximum,
                actual,
            }) => {
                assert_eq!(maximum, configured_decoded);
                assert_ne!(maximum, remaining);
                assert!(actual > configured_decoded);
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn aggregate_entry_and_depth_limits_are_enforced() {
        let mut decoder = PayloadDecoder::new(limits(1_048_576, 200));
        decoder.enter_container().unwrap();
        decoder.enter_container().unwrap();
        assert!(matches!(
            decoder.enter_container(),
            Err(PayloadDecodeError::Limit(
                ResourceLimitError::DepthExceeded { .. }
            ))
        ));
        decoder.decode(PayloadEncoding::Stored, b"one").unwrap();
        decoder.decode(PayloadEncoding::Stored, b"two").unwrap();
        assert!(matches!(
            decoder.decode(PayloadEncoding::Stored, b"three"),
            Err(PayloadDecodeError::Limit(
                ResourceLimitError::EntryCountExceeded { .. }
            ))
        ));
    }
}
