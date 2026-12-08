//! Command shortcuts: the `{0,<virtual key>,<modifier mask>}` tuple and the
//! spelling the platform writes for it; a command's picture descriptor; the
//! standard command a metadata kind is opened by.

use std::collections::BTreeMap;

use ibcmd_1c_text::{parse_1c_bool_flag, split_1c_braced_fields};

use crate::{picture_name, standard_picture_name};

/// Names the platform writes for the shortcut bitmask's CTRL and ALT bits.
///
/// The bits themselves are host-neutral -- the same `.cf` carries the same
/// `{0, virtual-key, modifier-mask}` tuple everywhere -- but `ibcmd` spells
/// them for the host it runs on, and that is the only thing that changes:
/// bit 8 is `Ctrl` on Windows and `Cmd` on macOS, bit 16 is `Alt` on Windows
/// and `Option` on macOS. Bit 4 stays `Shift`, the key name never moves, and
/// the modifier order is the same on both.
///
/// Measured on БСП базовая: of the 81 forms carrying `<Shortcut>`, 50 are
/// already byte-identical to the macOS reference tree and the other 31 become
/// byte-identical under exactly this substitution, with no residual
/// difference anywhere. The stand's reference trees are macOS captures
/// throughout -- 2 900 `Cmd` and 140 `Option` across uh/ut/ssl/sslbase, and
/// not one `Ctrl` or `Alt` -- so on this host the macOS spelling is what the
/// platform bytes say.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum ShortcutModifierStyle {
    Windows,
    Macos,
}

impl ShortcutModifierStyle {
    /// The spelling `ibcmd` uses on the host this export is running on.
    pub const fn host() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else {
            Self::Windows
        }
    }

    pub const fn ctrl(self) -> &'static str {
        match self {
            Self::Windows => "Ctrl",
            Self::Macos => "Cmd",
        }
    }

    pub const fn alt(self) -> &'static str {
        match self {
            Self::Windows => "Alt",
            Self::Macos => "Option",
        }
    }
}

pub fn parse_common_command_shortcut_value(value: &str) -> Option<String> {
    parse_common_command_shortcut_value_with_style(value, ShortcutModifierStyle::host())
}

pub fn parse_common_command_shortcut_value_with_style(
    value: &str,
    style: ShortcutModifierStyle,
) -> Option<String> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.len() != 3 || fields.first()?.trim() != "0" {
        return None;
    }
    let key_code = fields.get(1)?.trim().parse::<u16>().ok()?;
    let modifier_code = fields.get(2)?.trim().parse::<u16>().ok()?;
    let allowed = ibcmd_format_schema::form::SHORTCUT_MODIFIER_SHIFT
        | ibcmd_format_schema::form::SHORTCUT_MODIFIER_CTRL
        | ibcmd_format_schema::form::SHORTCUT_MODIFIER_ALT;
    if key_code == 0 || modifier_code & !allowed != 0 {
        return None;
    }
    let key = ibcmd_format_schema::form::shortcut_key_name(key_code)?;
    let mut parts = Vec::with_capacity(4);
    if modifier_code & ibcmd_format_schema::form::SHORTCUT_MODIFIER_CTRL != 0 {
        parts.push(style.ctrl().to_string());
    }
    if modifier_code & ibcmd_format_schema::form::SHORTCUT_MODIFIER_ALT != 0 {
        parts.push(style.alt().to_string());
    }
    if modifier_code & ibcmd_format_schema::form::SHORTCUT_MODIFIER_SHIFT != 0 {
        parts.push("Shift".to_string());
    }
    parts.push(key);
    Some(parts.join("+"))
}

/// Formats a `<Shortcut>` XML spelling into its native `{0,<key>,<modifiers>}`
/// braced representation (delegated to `ibcmd_format_schema::form`).
pub fn format_common_command_shortcut_value(text: &str) -> Option<String> {
    ibcmd_format_schema::form::format_shortcut_value(text)
}

// From `src/mssql_dump/mod.rs`.
pub fn parse_common_command_picture_value(
    value: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<(Option<String>, bool)> {
    let fields = split_1c_braced_fields(value, 0)?;
    if fields.first()?.trim() != "4" {
        return None;
    }
    let picture_kind = fields.get(1)?.trim().parse::<i32>().ok()?;
    let load_transparent = fields
        .get(6)
        .and_then(|field| parse_1c_bool_flag(field.trim()))
        .unwrap_or(false);
    if picture_kind == 0 {
        return Some((None, load_transparent));
    }
    if picture_kind == 1 {
        let ref_fields = split_1c_braced_fields(fields.get(2)?, 0)?;
        if let Some(name) = ref_fields
            .first()
            .and_then(|field| field.trim().parse::<i64>().ok())
            .and_then(picture_name)
        {
            return Some((Some(format!("StdPicture.{name}")), load_transparent));
        }
        if ref_fields.first()?.trim() == "0" {
            // Same bare-index reference the register table admits; reading past
            // the end of a one-element reference used to abort the whole
            // descriptor here, which is a third answer neither table means.
            let Some(uuid) = ref_fields.get(1).map(|field| field.trim()) else {
                return Some((Some("0".to_string()), load_transparent));
            };
            if let Some(reference) = standard_picture_name(uuid) {
                return Some((Some(reference.to_string()), load_transparent));
            }
            if let Some(reference) = object_refs.get(uuid)
                && reference.starts_with("CommonPicture.")
            {
                return Some((Some(reference.clone()), load_transparent));
            }
            // A uuid that names nothing in the configuration is still a
            // reference the platform writes: it spells it `<code>:<uuid>` --
            // the descriptor's own two members, joined -- rather than dropping
            // the picture.  Answering `None` here dropped the whole `<Picture>`
            // element, not just the name.
            //
            // Census over ERP УХ 3.2.12.6, Документооборот КОРП 3.0.21.3,
            // УТ 11.5.27.75, БСП демо и БСП базовая: of the 63 449 `<xr:Ref>`
            // values those five trees write, exactly three spellings occur --
            // 39 566 `CommonPicture.<name>`, 23 873 `StdPicture.<name>` and 16
            // of this shape, all of them `0:<uuid>`, all in ERP УХ, over 10
            // distinct uuids.  Every one of those uuids occurs *only* inside
            // form bodies and names no object anywhere in the configuration,
            // which is why the lookups above cannot answer them; the one that
            // also occurs outside a form body is an equally dangling
            // `<xr:Item xsi:type="xr:MDObjectRef">` of a subsystem's content
            // list, written there as the bare uuid.
            //
            // Restricted to a uuid the object index does not carry at all: a
            // uuid that does resolve, to something that is not a common
            // picture, is a different question this corpus does not observe.
            if !object_refs.contains_key(uuid) {
                return Some((Some(format!("0:{uuid}")), load_transparent));
            }
        }
    }
    Some((None, load_transparent))
}

pub use ibcmd_format_schema::commands::{
    command_interface_standard_command, command_interface_standard_command_for_code,
};

#[cfg(test)]
mod shortcut_tests {
    use super::*;

    #[test]
    fn space_shortcuts_use_the_same_key_name_on_each_host() {
        for style in [ShortcutModifierStyle::Windows, ShortcutModifierStyle::Macos] {
            assert_eq!(
                parse_common_command_shortcut_value_with_style("{0,32,0}", style).as_deref(),
                Some("Space")
            );
            assert_eq!(
                parse_common_command_shortcut_value_with_style("{0,32,28}", style),
                Some(format!("{}+{}+Shift+Space", style.ctrl(), style.alt()))
            );
            for raw in ["{0,32,1}", "{0,108,0}", "{0,32,0,0}"] {
                assert_eq!(
                    parse_common_command_shortcut_value_with_style(raw, style),
                    None
                );
            }
        }
    }

    #[test]
    fn shortcut_parse_and_format_are_bijective() {
        for (xml, raw) in [
            ("Space", "{0,32,0}"),
            ("Esc", "{0,27,0}"),
            ("Ctrl+Shift+Num +", "{0,107,12}"),
            ("Ctrl+Alt+Shift+F12", "{0,123,28}"),
            ("Num *", "{0,106,0}"),
            ("Ctrl+A", "{0,65,8}"),
        ] {
            assert_eq!(
                format_common_command_shortcut_value(xml).as_deref(),
                Some(raw)
            );
            assert_eq!(
                parse_common_command_shortcut_value_with_style(raw, ShortcutModifierStyle::Windows)
                    .as_deref(),
                Some(xml)
            );
        }
        for invalid in ["Spacebar", "Unknown+Space", "F13", "Num 10", "Cmd+A"] {
            assert_eq!(format_common_command_shortcut_value(invalid), None);
        }
    }
}
