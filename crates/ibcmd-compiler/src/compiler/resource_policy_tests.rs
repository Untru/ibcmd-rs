use super::*;
use ibcmd_core::{
    artifact::StorageProfileId, source_policy::SourceOperationPolicy, version::XmlDialect,
};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

// Serializes only generated large resource cases, including full bootstrap,
// even when CI uses the test harness's default parallelism.
static LARGE_RESOURCE_CASE: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub(super) fn large_resource_case_guard() -> std::sync::MutexGuard<'static, ()> {
    LARGE_RESOURCE_CASE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn axes() -> CompileAxes {
    CompileAxes::new(
        XmlDialect::parse("2.20").unwrap(),
        None,
        None,
        StorageProfileId::parse(SUPPORTED_STORAGE_PROFILE).unwrap(),
        None,
    )
}
fn target(key: &str) -> StoragePatchTarget {
    StoragePatchTarget::new(
        StorageKey::new(key).unwrap(),
        MultipartIdentity::single(),
        StorageProvenance::new("generated-source").unwrap(),
    )
}

#[test]
fn source_policy_dispatcher_accepts_real_raw_source_above_512_mib() {
    let _large_case = large_resource_case_guard();
    let bytes = vec![b'x'; MAX_STORAGE_PAYLOAD_BYTES + 1];
    assert!(matches!(
        compile_source_with_policy(
            &axes(),
            CompileRequest::new(
                target("raw.0"),
                SourcePayload::RawDeflated { bytes: &bytes }
            ),
            SourceOperationPolicy::Bounded,
            &mut || Ok(())
        ),
        Err(CompileError::Source { .. })
    ));
    let expected = Sha256::digest(&bytes);
    let entry = compile_source_with_policy(
        &axes(),
        CompileRequest::new(
            target("raw.0"),
            SourcePayload::RawDeflated { bytes: &bytes },
        ),
        SourceOperationPolicy::Source,
        &mut || Ok(()),
    )
    .unwrap();
    let packed = entry.outcome().compiled_payload().unwrap();
    let mut decoder = flate2::read::DeflateDecoder::new(packed.bytes());
    let mut block = [0; 8192];
    let mut length = 0;
    let mut digest = Sha256::new();
    loop {
        let read = decoder.read(&mut block).unwrap();
        if read == 0 {
            break;
        }
        length += read;
        digest.update(&block[..read]);
    }
    assert_eq!(length, bytes.len());
    assert_eq!(digest.finalize(), expected);
}

#[test]
fn source_policy_dispatcher_accepts_real_prepacked_source_above_512_mib() {
    let _large_case = large_resource_case_guard();
    // Build a complete stored-block DEFLATE stream, not an invalid oversized
    // placeholder. The known plaintext is generated one block at a time.
    let mut encoder = flate2::write::DeflateEncoder::new(
        Vec::with_capacity(MAX_STORAGE_PAYLOAD_BYTES + 1024 * 1024),
        flate2::Compression::none(),
    );
    for _ in 0..65_537 {
        encoder.write_all(&[b'x'; 8192]).unwrap();
    }
    let bytes = encoder.finish().unwrap();
    assert!(bytes.len() > MAX_STORAGE_PAYLOAD_BYTES);
    let source = PrepackedSource::base_free(
        FamilyId::parse("raw-template").unwrap(),
        StorageProvenance::new("generated-source").unwrap(),
        &bytes,
    );
    let request = CompileRequest::prepacked(
        StorageKey::new("prepacked.0").unwrap(),
        MultipartIdentity::single(),
        source,
    );
    assert!(matches!(
        compile_source_with_policy(
            &axes(),
            request.clone(),
            SourceOperationPolicy::Bounded,
            &mut || Ok(())
        ),
        Err(CompileError::Patch(StoragePatchBuildError::Storage(
            StorageBuildError::PayloadTooLarge { .. }
        )))
    ));
    let entry =
        compile_source_with_policy(&axes(), request, SourceOperationPolicy::Source, &mut || {
            Ok(())
        })
        .unwrap();
    let payload = entry.outcome().compiled_payload().unwrap();
    assert_eq!(payload.bytes(), bytes);
    assert_eq!(
        payload.sha256(),
        ibcmd_core::storage::Sha256Digest::for_bytes(&bytes)
    );
}

#[test]
fn source_policy_dispatcher_accepts_real_module_text_above_512_mib() {
    let _large_case = large_resource_case_guard();
    let mut text = vec![b'x'; MAX_STORAGE_PAYLOAD_BYTES + 1];
    text[..5].copy_from_slice(b"\xef\xbb\xbf//");
    assert!(matches!(
        compile_source_with_policy(
            &axes(),
            CompileRequest::new(
                target("module.0"),
                SourcePayload::ModuleText {
                    text: &text,
                    info: None
                }
            ),
            SourceOperationPolicy::Bounded,
            &mut || Ok(())
        ),
        Err(CompileError::Source { .. })
    ));
    let entry = compile_source_with_policy(
        &axes(),
        CompileRequest::new(
            target("module.0"),
            SourcePayload::ModuleText {
                text: &text,
                info: None,
            },
        ),
        SourceOperationPolicy::Source,
        &mut || Ok(()),
    )
    .unwrap();
    let packed = entry.outcome().compiled_payload().unwrap().bytes();
    let mut decoder = flate2::read::DeflateDecoder::new(packed);
    let mut inner = Vec::with_capacity(text.len() + text.len() / 8);
    decoder.read_to_end(&mut inner).unwrap();
    assert_eq!(decoder.total_in(), packed.len() as u64);
    let limits = ibcmd_core::limits::ResourceLimits::for_input_bytes(inner.len() as u64);
    let mut reader =
        ibcmd_v8::reader::StreamingReader::open(std::io::Cursor::new(inner), limits).unwrap();
    assert_eq!(
        reader
            .index()
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        ["info", "text"]
    );
    let actual = reader.read_named_data("text").unwrap().unwrap();
    assert_eq!(actual, text);
}

#[test]
fn source_policy_preserves_profile_provenance_syntax_and_cancellation_errors() {
    let request = || {
        CompileRequest::new(
            target("raw.0"),
            SourcePayload::RawDeflated { bytes: b"body" },
        )
    };
    let unknown = CompileAxes::new(
        XmlDialect::parse("3.0").unwrap(),
        None,
        None,
        StorageProfileId::parse(SUPPORTED_STORAGE_PROFILE).unwrap(),
        None,
    );
    assert!(matches!(
        compile_source_with_policy(
            &unknown,
            request(),
            SourceOperationPolicy::Source,
            &mut || Ok(())
        )
        .unwrap()
        .outcome(),
        StoragePatchOutcome::Unsupported { .. }
    ));
    let invalid = CompileRequest::new(
        target("metadata"),
        SourcePayload::MetadataXml { xml: b"not XML" },
    );
    assert!(matches!(
        compile_source_with_policy(&axes(), invalid, SourceOperationPolicy::Source, &mut || Ok(
            ()
        )),
        Err(CompileError::Source { .. })
    ));
    let mismatch = CompileRequest::new(
        target("packed"),
        SourcePayload::Prepacked(PrepackedSource::base_free(
            FamilyId::parse("raw-template").unwrap(),
            StorageProvenance::new("another-source").unwrap(),
            b"\x03\x00",
        )),
    );
    assert!(matches!(
        compile_source_with_policy(
            &axes(),
            mismatch,
            SourceOperationPolicy::Source,
            &mut || Ok(())
        ),
        Err(CompileError::PrepackedProvenanceMismatch { .. })
    ));
    let text = vec![b'x'; 65536];
    let mut calls = 0;
    let cancelled = compile_source_with_policy(
        &axes(),
        CompileRequest::new(
            target("module.0"),
            SourcePayload::ModuleText {
                text: &text,
                info: None,
            },
        ),
        SourceOperationPolicy::Source,
        &mut || {
            calls += 1;
            if calls == 8 {
                Err(StorageBuildError::Interrupted("controlled".into()))
            } else {
                Ok(())
            }
        },
    );
    assert!(matches!(
        cancelled,
        Err(CompileError::Patch(StoragePatchBuildError::Storage(
            StorageBuildError::Interrupted(_)
        )))
    ));
}

#[test]
fn source_policy_overlay_accepts_real_requests_above_262144() {
    let _large_case = large_resource_case_guard();
    let requests = (0..262_145).map(|index| {
        let source = PrepackedSource::base_free(
            FamilyId::parse("raw-template").unwrap(),
            StorageProvenance::new("generated-source").unwrap(),
            b"\x03\x00",
        );
        CompileRequest::prepacked(
            StorageKey::new(&index.to_string()).unwrap(),
            MultipartIdentity::single(),
            source,
        )
    });
    assert!(matches!(
        overlay::compile_overlay_with_policy(
            &axes(),
            requests.clone(),
            SourceOperationPolicy::Bounded,
            &mut || Ok(())
        ),
        Err(CompileError::Patch(
            StoragePatchBuildError::TooManyEntries {
                maximum: 262_144,
                actual: 262_145
            }
        ))
    ));
    let patch = overlay::compile_overlay_with_policy(
        &axes(),
        requests,
        SourceOperationPolicy::Source,
        &mut || Ok(()),
    )
    .unwrap();
    assert_eq!(patch.len(), 262_145);
    for (index, entry) in patch.entries().iter().enumerate() {
        assert_eq!(entry.target().key().as_str(), index.to_string());
        assert_eq!(
            entry.outcome().compiled_payload().unwrap().bytes(),
            b"\x03\x00"
        );
    }
}
