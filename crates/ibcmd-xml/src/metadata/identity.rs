//! Text domains of metadata identities, separate from displayed localized text.

/// A 1C object identifier: a Unicode letter or `_`, followed by Unicode
/// letters, numbers or `_`. Extracted unchanged from the external-object
/// header reader; this is not the ASCII grammar of an artifact/profile ID.
pub fn is_object_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_alphanumeric() || ch == '_')
}

/// Safe language-tag spelling for a localized metadata string. Native legacy
/// underscores and BCP47 hyphens separate nonempty ASCII alphanumeric subtags;
/// the primary token contains letters. No registry of known languages, primary
/// length, subtag length or subtag-count cap is imposed. Display text is not
/// validated by this predicate and keeps its Unicode and quote characters.
pub fn is_synonym_language_code(code: &str) -> bool {
    let mut parts = code.split(['-', '_']);
    parts
        .next()
        .is_some_and(|first| !first.is_empty() && first.bytes().all(|ch| ch.is_ascii_alphabetic()))
        && parts.all(|part| !part.is_empty() && part.bytes().all(|ch| ch.is_ascii_alphanumeric()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn object_name_domain_preserves_the_existing_unicode_predicate() {
        for good in ["Тест", "_x1", "ОбработкаА2", "资源É1"] {
            assert!(is_object_name(good), "{good}");
        }
        for bad in ["", "..", "1abc", "a.b", "a/b", "a b", "a\"b", "a\nb"] {
            assert!(!is_object_name(bad), "{bad:?}");
        }
    }
    #[test]
    fn language_tag_lexical_admission_has_no_invented_size_or_registry_cap() {
        for good in [
            "ru",
            "en-US",
            "ru_RU",
            "x-private",
            "zh-Hans-CN",
            "de-1996",
            "arbitraryprimary_Latn_REGION123_private",
        ] {
            assert!(is_synonym_language_code(good), "{good}");
        }
        for bad in [
            "", "e\"n", "en US", "en\nUS", "en--US", "-en", "en_", "en.US", "en/US",
        ] {
            assert!(!is_synonym_language_code(bad), "{bad:?}");
        }
    }
}
