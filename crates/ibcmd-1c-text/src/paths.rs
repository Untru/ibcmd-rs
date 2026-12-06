//! The file-name segment the source tree writes for a name: a character no
//! file system takes (a control character, or one of `<>:"/\|?*`) becomes
//! `_`, and a name left blank becomes `Unnamed`.
//!
//! It moved here verbatim, but for visibility, from the root's
//! `mssql_dump`, which reaches it by its old path.

pub fn sanitize_source_path_segment(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            output.push('_');
        } else {
            output.push(ch);
        }
    }
    if output.trim().is_empty() {
        "Unnamed".to_string()
    } else {
        output
    }
}

/// A native stored metadata name that can be preserved verbatim as one
/// source path segment. This is not the BSL identifier grammar: native
/// XML import/export admits punctuation, interior spaces and leading digits.
/// The XML readers trim surrounding whitespace; ordinary Windows file APIs
/// also normalize leading/trailing ASCII spaces and terminal periods. Device
/// names cannot identify files or folders, even with an extension. Keep this
/// path policy the same on every host (Microsoft Win32 file naming rules).
pub fn is_source_path_segment(value: &str) -> bool {
    let mut components = std::path::Path::new(value).components();
    matches!(components.next(), Some(std::path::Component::Normal(_)))
        && components.next().is_none()
        && value.trim() == value
        && !value.ends_with('.')
        && sanitize_source_path_segment(value) == value
        && !is_reserved_windows_stem(value)
}

fn is_reserved_windows_stem(value: &str) -> bool {
    // https://learn.microsoft.com/windows/win32/fileio/naming-a-file
    const DEVICES: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "COM¹", "COM²", "COM³", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7",
        "LPT8", "LPT9", "LPT¹", "LPT²", "LPT³",
    ];
    let stem = value
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ');
    DEVICES
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_and_control_characters_become_underscores() {
        assert_eq!(
            sanitize_source_path_segment("a<b>c:d\"e/f\\g|h?i*j\tk\u{7f}l"),
            "a_b_c_d_e_f_g_h_i_j_k_l"
        );
        assert_eq!(
            sanitize_source_path_segment("Справочник.Имя 1"),
            "Справочник.Имя 1"
        );
        assert_eq!(sanitize_source_path_segment(""), "Unnamed");
        assert_eq!(sanitize_source_path_segment(" \u{3000} "), "Unnamed");
        assert_eq!(sanitize_source_path_segment("\n"), "_");
    }

    #[test]
    fn verbatim_metadata_segments_are_distinct_from_bsl_identifiers() {
        for name in [
            "A#Probe",
            "#Probe",
            "1Probe",
            "Name With Space",
            "Name.Dot",
            "Name-Dash",
            "Имя_资源É1",
        ] {
            assert!(is_source_path_segment(name), "{name:?}");
        }
        for name in [
            "",
            " ",
            ".",
            "..",
            "a/b",
            "a\\b",
            "a:b",
            "a\"b",
            "a\nb",
            " leading",
            "trailing ",
            "terminal.",
            "NUL",
            "aux.xml",
            "COM¹",
            "LPT9",
            "CON .suffix",
        ] {
            assert!(!is_source_path_segment(name), "{name:?}");
        }
    }
}
