use super::*;

pub(super) fn envelope(header: [u8; 3], utf16: bool) -> Vec<u8> {
    let mut bytes = L::MAGIC.to_vec();
    bytes.extend([7; L::DIGEST_BYTES]);
    let mut body = vec![0; L::MIN_BODY_HEADER_BYTES];
    body[..header.len()].copy_from_slice(&header);
    body[L::SAFE_MODE] = 0x82;
    body[L::SECURITY_PROFILE] = L::EMPTY_STRING_MARKER;
    let name = "Русский";
    let metadata_start = L::SECURITY_PROFILE + 1;
    body[metadata_start] = if utf16 {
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
    body[metadata_start + 1] = u8::try_from(if utf16 {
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
fn file_and_sql_preserve_the_same_independently_measured_flag_fields() {
    for utf16 in [false, true] {
        for (header, unsafe_enabled) in [
            (L::UNSAFE_DISABLED_HEADER, false),
            (L::UNSAFE_ENABLED_HEADER, true),
        ] {
            let current = envelope(header, utf16);
            let value = decode_file_extension_zipped_info(&current).unwrap();
            assert_eq!(value.active_cas_root, "07".repeat(20));
            assert_eq!(value.version, "1.0");
            assert!(value.active && value.safe_mode);
            assert_eq!(value.unsafe_action_protection, unsafe_enabled);
            assert_eq!(value.security_profile_name, "");
            assert_eq!(decode_extension_zipped_info(&current).unwrap(), value);
        }
    }
}

#[test]
fn malformed_envelopes_are_not_empty_metadata() {
    let valid = envelope(L::UNSAFE_ENABLED_HEADER, false);
    for length in 0..valid.len() {
        assert!(decode_file_extension_zipped_info(&valid[..length]).is_err());
    }
    for at in [
        0,
        L::PREFIX_BYTES,
        L::PREFIX_BYTES + L::SAFE_MODE,
        L::PREFIX_BYTES + L::SECURITY_PROFILE,
        L::PREFIX_BYTES + L::SECURITY_PROFILE + 1,
        valid.len() - 1,
    ] {
        let mut bytes = valid.clone();
        bytes[at] = 0xff;
        assert!(decode_file_extension_zipped_info(&bytes).is_err());
    }
}

#[test]
fn native_header_and_named_profile_are_independent_security_fields() {
    // Native 27/1529 controls change a1->a2 when only unsafe protection is
    // enabled. The following empty profile marker is not another boolean.
    let disabled = envelope(L::UNSAFE_DISABLED_HEADER, false);
    let enabled = envelope(L::UNSAFE_ENABLED_HEADER, false);
    assert!(
        !decode_file_extension_zipped_info(&disabled)
            .unwrap()
            .unsafe_action_protection
    );
    assert!(
        decode_file_extension_zipped_info(&enabled)
            .unwrap()
            .unsafe_action_protection
    );
    for utf16 in [false, true] {
        let mut named = enabled.clone();
        let profile = if utf16 {
            "ТестПрофиль"
        } else {
            "ListProbeProfile"
        };
        let mut encoded = if utf16 {
            let words = profile.encode_utf16().collect::<Vec<_>>();
            let mut encoded = vec![L::UTF16_MARKER, words.len() as u8];
            encoded.extend(words.into_iter().flat_map(u16::to_le_bytes));
            encoded
        } else {
            let mut encoded = vec![L::UTF8_MARKER, profile.len() as u8];
            encoded.extend_from_slice(profile.as_bytes());
            encoded
        };
        let start = L::PREFIX_BYTES + L::SECURITY_PROFILE;
        named.splice(start..start + 1, encoded.drain(..));
        let decoded = decode_file_extension_zipped_info(&named).unwrap();
        assert_eq!(decoded.security_profile_name, profile);
        assert_eq!(decoded.version, "1.0");
        assert!(decoded.unsafe_action_protection && decoded.safe_mode);
        assert_eq!(decode_extension_zipped_info(&named).unwrap(), decoded);
        let range = extension_registry_version_range(&named).unwrap();
        assert_eq!(&named[range], &[L::UTF8_MARKER, 3, b'1', b'.', b'0']);
        for length in 0..named.len() {
            assert!(decode_file_extension_zipped_info(&named[..length]).is_err());
        }
    }
}

#[test]
fn inventory_native_order_quoting_and_exact_selection_are_total() {
    let mut packed = envelope(L::UNSAFE_ENABLED_HEADER, false);
    let start = L::PREFIX_BYTES + L::SECURITY_PROFILE;
    let profile = r#"Probe "Quoted"\Path"#;
    let mut field = vec![L::UTF8_MARKER, profile.len() as u8];
    field.extend_from_slice(profile.as_bytes());
    packed.splice(start..start + 1, field);
    let entry = |id: u8, name: &str, order: i64, purpose: i64| {
        NativeRegistryEntry::from_fields([id; 16], name.into(), order, purpose, 1, true, &packed)
            .unwrap()
    };
    let patch = entry(1, "Patch", 3, 0);
    let custom = entry(2, "Custom", 2, 1);
    let addon = entry(3, "AddOn", 1, 2);
    let entries = vec![addon.clone(), custom.clone(), patch.clone()];
    let native = render_native_registry(entries.clone(), None, true)
        .unwrap()
        .unwrap();
    let lines = native
        .lines()
        .filter(|line| line.starts_with("name"))
        .collect::<Vec<_>>();
    assert_eq!(
        lines,
        [
            "name                         : \"Patch\"",
            "name                         : \"Custom\"",
            "name                         : \"AddOn\""
        ]
    );
    let selected = render_native_registry(entries.clone(), Some("Patch"), false)
        .unwrap()
        .unwrap();
    assert_eq!(
        selected,
        concat!(
            "name                         : \"Patch\"\n",
            "version                      : \"1.0\"\n",
            "active                       : yes\n",
            "purpose                      : patch\n",
            "safe-mode                    : yes\n",
            "security-profile-name        : \"Probe \"\"Quoted\"\"\\Path\"\n",
            "unsafe-action-protection     : yes\n",
            "used-in-distributed-infobase : yes\n",
            "scope                        : infobase\n",
            "hash-sum                     : \"BwcHBwcHBwcHBwcHBwcHBwcHBwc=\"\n\n\n"
        )
    );
    assert_eq!(
        render_native_registry(entries, Some("patch"), false).unwrap(),
        None
    );
    assert_eq!(
        render_native_registry(Vec::new(), None, true).unwrap(),
        Some(String::new())
    );
    assert!(render_native_registry(vec![patch.clone(), patch.clone()], None, true).is_err());
    assert!(
        render_native_registry(vec![patch, entry(4, "AnotherPatch", 3, 0)], None, true).is_err()
    );
    assert!(
        NativeRegistryEntry::from_fields([1; 16], "Bad".into(), 1, 3, 1, false, &packed).is_err()
    );
    assert!(
        NativeRegistryEntry::from_fields([1; 16], "Bad\nName".into(), 1, 0, 1, false, &packed)
            .is_err()
    );
}

#[test]
fn named_local_active_root_validates_whole_registry_and_exact_name() {
    let packed = envelope(L::UNSAFE_ENABLED_HEADER, false);
    let entry = |id: u8, name: &str, order: i64, scope: i64, distributed: bool| {
        NativeRegistryEntry::from_fields(
            [id; 16],
            name.into(),
            order,
            0,
            scope,
            distributed,
            &packed,
        )
        .unwrap()
    };
    let selected = entry(1, "Patch", 1, 1, false);
    assert_eq!(
        named_local_active_root(std::slice::from_ref(&selected), "Patch")
            .unwrap()
            .unwrap()
            .to_hex(),
        "07".repeat(20)
    );
    assert!(
        named_local_active_root(std::slice::from_ref(&selected), "patch")
            .unwrap()
            .is_none()
    );
    for other in [
        entry(2, "PATCH", 2, 1, false),
        entry(1, "Other", 2, 1, false),
    ] {
        assert!(named_local_active_root(&[selected.clone(), other], "Patch").is_err());
    }
    for flagged in [
        entry(2, "Other", 2, 0, false),
        entry(2, "Other", 2, 1, true),
    ] {
        let inventory = [selected.clone(), flagged];
        assert!(
            named_local_active_root(&inventory, "Patch")
                .unwrap()
                .is_some()
        );
        assert!(named_local_active_root(&inventory, "Other").is_err());
        assert!(
            named_local_active_root(&inventory, "Absent")
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn all_local_active_roots_preserve_complete_registry_and_reject_any_unclassified_member() {
    let make = |id: u8, name: &str, order: i64, scope: i64, distributed: bool, digest: u8| {
        let mut packed = envelope(L::UNSAFE_ENABLED_HEADER, false);
        packed[L::MAGIC.len()..L::PREFIX_BYTES].fill(digest);
        NativeRegistryEntry::from_fields(
            [id; 16],
            name.into(),
            order,
            0,
            scope,
            distributed,
            &packed,
        )
        .unwrap()
    };
    // Inactive use flags are not a reason to omit a stored active image.
    let first = make(1, "First", 2, 1, false, 7);
    let second = make(2, "Second", 1, 1, false, 9);
    let actual = all_local_active_roots(&[first.clone(), second.clone()]).unwrap();
    assert_eq!(
        actual
            .iter()
            .map(|(name, hash)| (name.as_str(), hash.to_hex()))
            .collect::<Vec<_>>(),
        vec![("First", "07".repeat(20)), ("Second", "09".repeat(20))]
    );
    assert!(all_local_active_roots(&[]).unwrap().is_empty());
    for invalid in [
        make(2, "Other", 1, 0, false, 9),
        make(2, "Other", 1, 1, true, 9),
        make(2, "Other", 1, 1, false, 0),
        make(2, "FIRST", 1, 1, false, 9),
        make(1, "Other", 1, 1, false, 9),
        make(2, "Other", 2, 1, false, 9),
    ] {
        assert!(all_local_active_roots(&[first.clone(), invalid]).is_err());
    }
}
