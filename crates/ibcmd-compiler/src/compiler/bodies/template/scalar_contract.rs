use super::*;

#[test]
fn scalar_payload_compatibility_preserves_native_binary_bytes_and_legacy_bom() {
    let profile = TemplateCodecProfile::fixture();
    let bytes = [0, 1, 0, 255];
    let expected = b"\xef\xbb\xbf{1,\r\n{#base64:AAEA/w==}\r\n}";
    for kind in [TemplateKind::BinaryData, TemplateKind::AddIn] {
        let packed = compile_template(&profile, kind, TemplateSource::Bytes(&bytes)).unwrap();
        assert_eq!(inflate(&packed).unwrap(), expected);
        for plain in [expected.as_slice(), b"{1,{#base64:AAEA/w==}}"] {
            let packed = deflate_bytes(plain).unwrap();
            let body = decode_template(&profile, kind, &packed).unwrap();
            assert_eq!(body.exact_bytes(), Some(bytes.as_slice()));
        }
    }
    let packed = compile_template(
        &profile,
        TemplateKind::BinaryData,
        TemplateSource::Bytes(&[0; 48]),
    )
    .unwrap();
    assert_eq!(
        inflate(&packed).unwrap(),
        concat!(
            "\u{feff}{1,\r\n{#base64:",
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "\r\r\n}\r\n}"
        )
        .as_bytes()
    );
}

#[test]
fn scalar_payload_compatibility_keeps_text_bytes_without_encoding_conversion() {
    let profile = TemplateCodecProfile::fixture();
    for bytes in [
        b"".as_slice(),
        b"text\0body",
        b"\xff\xfeA\0\r\0\n\0",
        b"\xff\0\x80",
        "\u{feff}quotes\"\r\nстрока".as_bytes(),
    ] {
        let packed = compile_template(
            &profile,
            TemplateKind::TextDocument,
            TemplateSource::Bytes(bytes),
        )
        .unwrap();
        assert_eq!(inflate(&packed).unwrap(), bytes);
        assert_eq!(
            decode_template(&profile, TemplateKind::TextDocument, &packed)
                .unwrap()
                .exact_bytes(),
            Some(bytes)
        );
    }
}

#[test]
fn scalar_payload_compatibility_preserves_error_variants_and_messages() {
    let profile = TemplateCodecProfile::fixture();
    for (plain, reason) in [
        (
            b"{1}".as_slice(),
            "native value has invalid binary Template root shape",
        ),
        (
            b"{2,{#base64:QQ==}}",
            "native value has invalid binary Template marker shape",
        ),
        (
            b"{1,0}",
            "native value has invalid binary Template payload shape",
        ),
    ] {
        let error = decode_template(
            &profile,
            TemplateKind::BinaryData,
            &deflate_bytes(plain).unwrap(),
        )
        .unwrap_err();
        assert_eq!(error, TemplateCodecError::Native(reason.into()));
        assert_eq!(
            error.to_string(),
            format!("native Template codec rejected data: {reason}")
        );
    }
    let error = decode_template(
        &profile,
        TemplateKind::BinaryData,
        &deflate_bytes(b"{1,{invalid}}").unwrap(),
    )
    .unwrap_err();
    assert_eq!(
        error,
        TemplateCodecError::InvalidShape("binary Template payload wrapper is invalid".into())
    );
    assert_eq!(
        error.to_string(),
        "Template body is invalid: binary Template payload wrapper is invalid"
    );
}

#[test]
fn scalar_payload_compatibility_rejects_incomplete_or_extra_streams() {
    let profile = TemplateCodecProfile::fixture();
    for kind in [TemplateKind::TextDocument, TemplateKind::BinaryData] {
        let valid = compile_template(&profile, kind, TemplateSource::Bytes(b"body")).unwrap();
        let mut truncated = valid.clone();
        truncated.pop();
        let mut trailing = valid;
        trailing.push(0);
        for invalid in [truncated, trailing] {
            assert!(matches!(
                decode_template(&profile, kind, &invalid),
                Err(TemplateCodecError::Native(_))
            ));
        }
    }
}
