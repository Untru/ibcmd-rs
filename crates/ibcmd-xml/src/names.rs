//! XML 1.0 NCName lexical domain shared by namespace and XDTO writers.

/// XML namespace local names, with the complete Unicode NCName ranges.
/// No path, length or BSL identifier policy is applied here.
pub fn is_ncname(name: &str) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(is_ncname_start_char) && characters.all(is_ncname_char)
}

fn is_ncname_start_char(character: char) -> bool {
    matches!(
        character,
        'A'..='Z'
            | '_'
            | 'a'..='z'
            | '\u{c0}'..='\u{d6}'
            | '\u{d8}'..='\u{f6}'
            | '\u{f8}'..='\u{2ff}'
            | '\u{370}'..='\u{37d}'
            | '\u{37f}'..='\u{1fff}'
            | '\u{200c}'..='\u{200d}'
            | '\u{2070}'..='\u{218f}'
            | '\u{2c00}'..='\u{2fef}'
            | '\u{3001}'..='\u{d7ff}'
            | '\u{f900}'..='\u{fdcf}'
            | '\u{fdf0}'..='\u{fffd}'
            | '\u{10000}'..='\u{effff}'
    )
}

fn is_ncname_char(character: char) -> bool {
    is_ncname_start_char(character)
        || matches!(
            character,
            '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_xdto_names_and_prefixes_share_the_xml_lexical_domain() {
        for name in ["Name", "_", "Справочник", "a-b.c9", "a\u{301}"] {
            assert!(is_ncname(name), "{name:?}");
        }
        for name in ["", "9Name", "Sales & Service", "A B", "A:B", "a#b", "a/b"] {
            assert!(!is_ncname(name), "{name:?}");
        }
    }
}
