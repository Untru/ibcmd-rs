//! The XML spellings of the platform's colour tables: the `web:`, `win:` and
//! `style:` prefixes the metadata model and the body readers write.
//!
//! The tables themselves are [`crate::web_color`], [`crate::windows_color`]
//! and [`crate::style_item`]. This module is the one place that turns a stored
//! code into the name the platform writes, and back, so a prefix is spelled in
//! one place and not in every reader and writer that needs it.

use crate::{palette, style_item, web_color, windows_color};

/// The `web:<Name>` the platform writes for a stored web-colour code.
///
/// The table is the platform's complete enumeration, so no code the platform
/// defines is refused here: `parse_style_item_properties_from_text` ->
/// `parse_style_color_value` treats an unnamed code as a refusal of the
/// *entire* StyleItem, not a partial result, and one unmapped colour code is
/// indistinguishable from "no legacy family decoder recognized this storage
/// entry" in the export report.
pub fn web(code: i32) -> Option<String> {
    web_color::by_code(code).map(|name| format!("web:{name}"))
}

/// The stored web-colour code a `web:<Name>` spelling means, bare names
/// accepted.
pub fn web_code(value: &str) -> Option<i32> {
    web_color::by_name(value.strip_prefix("web:").unwrap_or(value))
}

/// The `win:<Name>` the platform writes for a stored Windows colour code.
pub fn win(code: i32) -> Option<String> {
    windows_color::by_code(code).map(|name| format!("win:{name}"))
}

/// The `pal:<Name>` the platform writes for a stored 8.5 palette index.
pub fn palette(index: u8) -> Option<String> {
    palette::by_index(index).map(|name| format!("pal:{name}"))
}

/// The `style:<Name>` the platform writes for a stored colour code, `None` for
/// a code that names a font or nothing.
pub fn style_color(code: i32) -> Option<String> {
    style_item::color_by_code(code).map(|item| format!("style:{}", item.name))
}

/// The `style:<Name>` the platform writes for a stored font code, `None` for a
/// code that names a colour or nothing.
pub fn style_font(code: i32) -> Option<String> {
    style_item::font_by_code(code).map(|item| format!("style:{}", item.name))
}

/// System font references: the same ordinals in MXL and managed-form font
/// tuples. All three are witnessed in the native generated fixtures.
const SYSTEM_FONTS: &[(&str, &str)] = &[
    ("0", "sys:DefaultGUIFont"),
    ("1", "sys:OEMFixedFont"),
    ("2", "sys:ANSIFixedFont"),
];

pub fn system_font(code: &str) -> Option<&'static str> {
    SYSTEM_FONTS
        .iter()
        .find_map(|(ordinal, name)| (*ordinal == code).then_some(*name))
}

pub fn system_font_code(name: &str) -> Option<&'static str> {
    SYSTEM_FONTS
        .iter()
        .find_map(|(ordinal, known)| (*known == name).then_some(*ordinal))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_system_font_spellings_are_reversible() {
        for (code, name) in SYSTEM_FONTS {
            assert_eq!(system_font(code), Some(*name));
            assert_eq!(system_font_code(name), Some(*code));
        }
        assert_eq!(system_font("01"), None);
        assert_eq!(system_font("999"), None);
        assert_eq!(system_font_code("sys:Unknown"), None);
    }
}
