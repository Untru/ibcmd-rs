use super::*;

fn envelope(header: [u8; 3], utf16: bool) -> Vec<u8> {
    let mut bytes = L::MAGIC.to_vec();
    bytes.extend([7; L::DIGEST_BYTES]);
    let mut body = vec![0; L::BODY_HEADER_BYTES];
    body[..header.len()].copy_from_slice(&header);
    body[L::SAFE_MODE] = 0x82;
    body[L::UNSAFE_ACTION_PROTECTION] = 0x81;
    let name = "Русский";
    body[L::METADATA_ENCODING] = if utf16 {
        L::UTF16_MARKER
    } else {
        L::UTF8_MARKER
    };
    let metadata = if utf16 {
        name.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    } else {
        name.as_bytes().to_vec()
    };
    body[L::METADATA_UNITS] = u8::try_from(if utf16 {
        metadata.len() / 2
    } else {
        metadata.len()
    })
    .unwrap();
    bytes.extend(body);
    bytes.extend(metadata);
    bytes.extend([L::UTF8_MARKER, 3]);
    bytes.extend(b"1.0");
    bytes.extend([0x82, 0x81, 0x20]);
    bytes
}

#[test]
fn file_and_sql_profiles_preserve_values_and_stay_distinct() {
    for utf16 in [false, true] {
        let current = envelope(L::CURRENT_HEADER, utf16);
        let value = decode_file_extension_zipped_info(&current).unwrap();
        assert_eq!(value.active_cas_root, "07".repeat(20));
        assert_eq!(value.version, "1.0");
        assert!(value.active && value.safe_mode && !value.unsafe_action_protection);
        assert_eq!(decode_extension_zipped_info(&current).unwrap(), value);
        let legacy = envelope(L::LEGACY_HEADER, utf16);
        assert_eq!(decode_extension_zipped_info(&legacy).unwrap(), value);
        assert!(decode_file_extension_zipped_info(&legacy).is_err());
    }
}

#[test]
fn malformed_envelopes_are_not_empty_metadata() {
    let valid = envelope(L::CURRENT_HEADER, false);
    for length in 0..valid.len() {
        assert!(decode_file_extension_zipped_info(&valid[..length]).is_err());
    }
    for at in [
        0,
        L::PREFIX_BYTES,
        L::PREFIX_BYTES + L::SAFE_MODE,
        L::PREFIX_BYTES + L::METADATA_ENCODING,
        valid.len() - 1,
    ] {
        let mut bytes = valid.clone();
        bytes[at] = 0xff;
        assert!(decode_file_extension_zipped_info(&bytes).is_err());
    }
}
