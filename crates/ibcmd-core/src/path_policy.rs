//! Portable, non-renaming filesystem component admission.
//!
//! This policy is independent of configuration metadata and storage names:
//! a caller that publishes one directory per supplied name must not silently
//! change those names on Windows or accept names only valid on Unix.

use std::path::{Component, Path};

pub fn is_portable_path_component(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        stem.strip_prefix(*prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    });
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.trim_end_matches([' ', '.']) == name
        && !name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch))
        && !device
        && matches!(
            Path::new(name).components().next(),
            Some(Component::Normal(_))
        )
        && Path::new(name).components().count() == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_component_rejects_device_aliases_and_unsafe_path_syntax() {
        for value in [
            "",
            ".",
            "..",
            "NUL .txt",
            "CONIN$",
            "conout$.a",
            "prn",
            "Aux.txt",
            "LPT¹",
            "com³.b",
            "COM9",
            "lpt1",
            "\\root",
            "a/b",
            "a:b",
            "a?b",
            "a.",
            "a ",
            "a\n",
        ] {
            assert!(!is_portable_path_component(value), "{value:?}");
        }
        for value in ["Альфа", "A.B", "COM10", "LPT0", "NULx", "a b"] {
            assert!(is_portable_path_component(value), "{value:?}");
        }
    }
}
