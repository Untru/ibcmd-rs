//! Complete admission of measured Style rows. These are copied untouched at
//! first application; only the root descriptor contributes a registry entry.
use std::collections::BTreeSet;

use anyhow::{Context, Result, bail, ensure};
pub use ibcmd_1c_vocab::style_item::Kind as StyleItemKind;
use ibcmd_1c_vocab::{border as border_vocab, palette, style_item, web_color, windows_color};
use ibcmd_core::identity::ObjectUuid;
pub use ibcmd_schema::metadata_storage_facts::StyleBodyLayout as Layout;

use crate::compiler::families::native::{
    NativeValue, exact_token, parse_optional_bom, required_list, required_token,
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Key {
    Standard(i32),
    Custom(ObjectUuid),
}

type Lookup<'a> = dyn Fn(&str) -> Option<StyleItemKind> + 'a;

fn key(value: &NativeValue, lookup: &Lookup<'_>, kind: StyleItemKind) -> Result<Key> {
    match required_list(value, "style key")? {
        [code] => {
            let code = required_token(code, "standard style code")?.parse::<i32>()?;
            let item = style_item::by_code(code).context("unknown standard style item")?;
            ensure!(
                item.kind == kind,
                "standard style item has wrong value kind"
            );
            Ok(Key::Standard(code))
        }
        [marker, id] => {
            exact_token(marker, "0", "custom style item marker")?;
            let id = required_token(id, "custom style item UUID")?;
            let uuid = ObjectUuid::parse(id)?;
            ensure!(
                lookup(id) == Some(kind),
                "style reference lacks a matching declared StyleItem"
            );
            Ok(Key::Custom(uuid))
        }
        _ => bail!("invalid style item identity tuple"),
    }
}

fn color(value: &NativeValue, layout85: bool, lookup: &Lookup<'_>) -> Result<()> {
    let fields = required_list(value, "style colour")?;
    let (variant, code) = match fields {
        [revision, variant, code] if !layout85 => {
            exact_token(revision, Layout::COLOR_REVISION_83, "style colour revision")?;
            (variant, code)
        }
        [revision, variant, code, repeated] if layout85 => {
            exact_token(revision, Layout::COLOR_REVISION_85, "style colour revision")?;
            let variant_token = required_token(variant, "style colour variant")?;
            let repeated = required_token(repeated, "style colour trailer")?;
            if variant_token == Layout::COLOR_AUTO_OR_PALETTE
                && repeated == Layout::COLOR_PALETTE_TRAILER
            {
                let [scalar] = required_list(code, "style palette colour")? else {
                    bail!("invalid palette scalar");
                };
                ensure!(
                    palette::by_index(required_token(scalar, "palette index")?.parse::<u8>()?)
                        .is_some(),
                    "unknown palette colour"
                );
                return Ok(());
            }
            ensure!(
                repeated == Layout::ZERO || repeated == variant_token,
                "invalid 8.5 colour trailer"
            );
            (variant, code)
        }
        _ => bail!("invalid style colour tuple"),
    };
    match required_token(variant, "style colour variant")? {
        Layout::COLOR_RGB
        | Layout::COLOR_WINDOWS
        | Layout::COLOR_WEB
        | Layout::COLOR_AUTO_OR_PALETTE => {
            let [scalar] = required_list(code, "style colour scalar")? else {
                bail!("invalid style colour scalar tuple");
            };
            let scalar = required_token(scalar, "style colour scalar value")?;
            match variant.as_token() {
                Some(Layout::COLOR_RGB) => ensure!(
                    scalar.parse::<u32>()? <= 0xff_ffff,
                    "invalid style RGB colour"
                ),
                Some(Layout::COLOR_WINDOWS) => ensure!(
                    windows_color::by_code(scalar.parse::<i32>()?).is_some(),
                    "unknown Windows colour"
                ),
                Some(Layout::COLOR_WEB) => ensure!(
                    web_color::by_code(scalar.parse::<i32>()?).is_some(),
                    "unknown web colour"
                ),
                Some(Layout::COLOR_AUTO_OR_PALETTE) => {
                    ensure!(scalar == Layout::ZERO, "invalid automatic style colour")
                }
                _ => unreachable!(),
            }
        }
        Layout::COLOR_STYLE => {
            key(code, lookup, StyleItemKind::Color)?;
        }
        _ => bail!("unmeasured style colour variant"),
    }
    Ok(())
}

fn font(value: &NativeValue, layout85: bool, lookup: &Lookup<'_>) -> Result<()> {
    let [revision, kind, mask, rest @ ..] = required_list(value, "style font")? else {
        bail!("incomplete style font");
    };
    exact_token(
        revision,
        if layout85 {
            Layout::FONT_REVISION_85
        } else {
            Layout::FONT_REVISION_83
        },
        "style font revision",
    )?;
    let mask = required_token(mask, "style font mask")?.parse::<u32>()?;
    let known = Layout::FONT_HEIGHT
        | Layout::FONT_WEIGHT
        | Layout::FONT_ITALIC
        | Layout::FONT_UNDERLINE
        | Layout::FONT_STRIKEOUT
        | Layout::FONT_FACE
        | Layout::FONT_SCALE;
    ensure!(
        mask & !known == 0,
        "style font has unrepresented mask members"
    );
    let kind = required_token(kind, "style font kind")?;
    if kind == Layout::FONT_ABSOLUTE {
        return absolute_font(rest, layout85);
    }
    let mut members = rest.iter();
    match kind {
        Layout::FONT_STYLE => {
            key(
                members.next().context("style font reference missing")?,
                lookup,
                StyleItemKind::Font,
            )?;
        }
        Layout::FONT_WINDOWS => {
            let [code] = required_list(
                members.next().context("WindowsFont reference missing")?,
                "WindowsFont reference",
            )?
            else {
                bail!("invalid WindowsFont reference");
            };
            let code = required_token(code, "WindowsFont code")?;
            let known = matches!(
                code,
                Layout::WINDOWS_FONT_GUI | Layout::WINDOWS_FONT_ANSI_FIXED
            );
            ensure!(known, "unknown WindowsFont code");
        }
        Layout::FONT_AUTO => {}
        _ => bail!("unknown style font kind"),
    }
    for bit in [
        Layout::FONT_HEIGHT,
        Layout::FONT_WEIGHT,
        Layout::FONT_ITALIC,
        Layout::FONT_UNDERLINE,
        Layout::FONT_STRIKEOUT,
    ] {
        if mask & bit == 0 {
            continue;
        }
        let member = required_token(
            members.next().context("style font member missing")?,
            "style font member",
        )?;
        if bit == Layout::FONT_HEIGHT || bit == Layout::FONT_WEIGHT {
            member.parse::<i32>()?;
        } else {
            let valid = matches!(member, Layout::ZERO | Layout::ONE);
            ensure!(valid, "invalid style font boolean");
        }
    }
    if mask & Layout::FONT_FACE != 0 {
        ensure!(
            members
                .next()
                .context("style font face missing")?
                .as_text()
                .is_some(),
            "invalid style font face"
        );
    }
    exact_token(
        members.next().context("style font unit missing")?,
        "1",
        "style font unit",
    )?;
    let scale = members.next().context("style font scale missing")?;
    required_token(scale, "style font scale")?.parse::<i32>()?;
    ensure!(members.next().is_none(), "extra style font fields");
    Ok(())
}

fn absolute_font(rest: &[NativeValue], layout85: bool) -> Result<()> {
    // Absolute fonts store the full LOGFONT record, even when only some
    // optional properties are declared by the mask. 8.5 adds its final unit
    // flag to precisely this shape.
    let [
        height,
        width,
        escapement,
        orientation,
        weight,
        italic,
        underline,
        strikeout,
        char_set,
        out_precision,
        clip_precision,
        quality,
        pitch_family,
        face,
        unit,
        scale,
        trailer @ ..,
    ] = rest
    else {
        bail!("incomplete absolute style font");
    };
    for value in [height, width, escapement, orientation, weight, scale] {
        required_token(value, "LOGFONT numeric member")?.parse::<i32>()?;
    }
    for byte in [
        char_set,
        out_precision,
        clip_precision,
        quality,
        pitch_family,
    ] {
        required_token(byte, "LOGFONT byte member")?.parse::<u8>()?;
    }
    for flag in [italic, underline, strikeout] {
        let flag = required_token(flag, "LOGFONT boolean")?;
        let valid = matches!(flag, Layout::ZERO | Layout::ONE);
        ensure!(valid, "invalid absolute font boolean");
    }
    ensure!(face.as_text().is_some(), "invalid absolute font face");
    exact_token(unit, "1", "absolute font unit")?;
    match trailer {
        [] if !layout85 => {}
        [flag] if layout85 => exact_token(flag, "0", "absolute font 8.5 flag")?,
        _ => bail!("invalid absolute style font trailer"),
    }
    Ok(())
}

fn border(value: &NativeValue, lookup: &Lookup<'_>) -> Result<()> {
    match required_list(value, "style border")? {
        [revision, kind, reference, first, second, third] => {
            exact_token(revision, "3", "style border revision")?;
            exact_token(kind, "1", "style border reference kind")?;
            key(reference, lookup, StyleItemKind::Border)?;
            for field in [first, second, third] {
                exact_token(field, "0", "style border reserved field")?;
            }
        }
        [revision, kind, no_ref, style, width, reserved, appearance] => {
            exact_token(revision, "3", "style border revision")?;
            exact_token(kind, "0", "direct style border kind")?;
            let [marker] = required_list(no_ref, "direct border reference")? else {
                bail!("direct border unexpectedly names an object");
            };
            exact_token(marker, "0", "absent border reference")?;
            ensure!(
                border_vocab::control_border_name(
                    required_token(style, "border style")?.parse::<i64>()?
                )
                .is_some(),
                "unknown direct border style"
            );
            required_token(width, "border width")?.parse::<u32>()?;
            exact_token(reserved, "0", "direct border reserved field")?;
            exact_token(
                appearance,
                Layout::DIRECT_BORDER_APPEARANCE,
                "direct border appearance",
            )?;
        }
        _ => bail!("invalid style border tuple"),
    }
    Ok(())
}

/// Admit only a complete typed body with closed, correctly typed references.
/// No reconstruction, normalization, or decoding fallback alters its bytes.
pub fn validate_plaintext(plain: &[u8], layout85: bool, lookup: &Lookup<'_>) -> Result<()> {
    let tree = parse_optional_bom(plain)?;
    let [revision, count, tail @ ..] = required_list(&tree, "style body")? else {
        bail!("incomplete style body header");
    };
    exact_token(
        revision,
        if layout85 {
            Layout::REVISION_85
        } else {
            Layout::REVISION_83
        },
        "style body revision",
    )?;
    let count = required_token(count, "style item count")?.parse::<usize>()?;
    let expected = count
        .checked_add(usize::from(layout85))
        .context("style body count overflow")?;
    ensure!(
        tail.len() == expected,
        "style body count differs from its fields"
    );
    let (items, trailer) = tail.split_at(count);
    let mut keys = BTreeSet::new();
    for item in items {
        let [identity, kind, value] = required_list(item, "style item")? else {
            bail!("invalid style item tuple");
        };
        let kind = match required_token(kind, "style item kind")? {
            Layout::VALUE_COLOR => StyleItemKind::Color,
            Layout::VALUE_FONT => StyleItemKind::Font,
            Layout::VALUE_BORDER => StyleItemKind::Border,
            _ => bail!("unknown style item kind"),
        };
        ensure!(
            keys.insert(key(identity, lookup, kind)?),
            "duplicate style item key"
        );
        match kind {
            StyleItemKind::Color => color(value, layout85, lookup)?,
            StyleItemKind::Font => font(value, layout85, lookup)?,
            StyleItemKind::Border => border(value, lookup)?,
        }
    }
    if let [trailer] = trailer {
        match required_list(trailer, "brand colour trailer")? {
            [marker] => exact_token(marker, "0", "absent brand colour")?,
            [marker, entry] => {
                exact_token(marker, "1", "present brand colour")?;
                let [kind, value] = required_list(entry, "brand colour entry")? else {
                    bail!("invalid brand colour entry");
                };
                exact_token(kind, "0", "brand colour slot")?;
                color(value, true, lookup)?;
            }
            _ => bail!("invalid brand colour trailer"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_plaintext;

    #[test]
    fn full_native_style_value_shapes_keep_platform_layouts() {
        // Each value shape is preserved from independently imported and
        // applied synthetic configurations on both profiles.
        for (layout85, colour, fonts, trailer) in [
            (
                false,
                vec![
                    "{3,0,{123}}",
                    "{3,1,{5}}",
                    "{3,2,{119}}",
                    "{3,3,{-1}}",
                    "{3,4,{0}}",
                ],
                vec![
                    r#"{7,0,15,120,0,0,0,700,1,0,0,0,0,0,0,0,"Arial",1,100}"#,
                    "{7,1,2,{0},120,1,100}",
                    "{7,2,62,{-31},120,700,1,0,1,1,100}",
                    r#"{7,2,515,{-31},120,"Arial",1,90}"#,
                    "{7,3,2,120,1,100}",
                ],
                "",
            ),
            (
                true,
                vec![
                    "{4,0,{123},0}",
                    "{4,1,{5},1}",
                    "{4,2,{119},2}",
                    "{4,3,{-1},3}",
                    "{4,4,{0},4}",
                    "{4,4,{8},5}",
                ],
                vec![
                    r#"{8,0,15,120,0,0,0,700,1,0,0,0,0,0,0,0,"Arial",1,100,0}"#,
                    "{8,1,2,{0},120,1,100}",
                    "{8,2,62,{-31},120,700,1,0,1,1,100}",
                    r#"{8,2,515,{-31},120,"Arial",1,90}"#,
                    "{8,3,2,120,1,100}",
                ],
                ",{1,{0,{4,0,{3412651},0}}}",
            ),
        ] {
            let revision = if layout85 { "2" } else { "1" };
            for colour in colour {
                for font in &fonts {
                    for border in [
                        "{3,1,{-18},0,0,0}",
                        "{3,0,{0},0,2,0,00000000-0000-0000-0000-000000000000}",
                    ] {
                        let text = format!(
                            "{{{revision},3,{{{{-1}},0,{colour}}},{{{{-20}},1,{font}}},{{{{-18}},2,{border}}}{trailer}}}"
                        );
                        validate_plaintext(text.as_bytes(), layout85, &|_| None)
                            .unwrap_or_else(|err| panic!("{text}: {err:#}"));
                    }
                }
            }
        }
    }

    #[test]
    fn absolute_font_byte_fields_are_bounded_on_both_profiles() {
        for (modern, rev, version, unit, trailer) in
            [(false, "1", "7", "", ""), (true, "2", "8", ",0", ",{0}")]
        {
            for position in 0..5 {
                for byte in ["0", "255", "-1", "256"] {
                    let mut values = ["0"; 5];
                    values[position] = byte;
                    let values = values.join(",");
                    let font = format!(
                        r#"{{{version},0,15,120,0,0,0,700,1,0,0,{values},"Arial",1,100{unit}}}"#
                    );
                    let text = format!("{{{rev},1,{{{{-20}},1,{font}}}{trailer}}}");
                    assert_eq!(
                        validate_plaintext(text.as_bytes(), modern, &|_| None).is_ok(),
                        matches!(byte, "0" | "255"),
                        "{text}"
                    );
                }
            }
        }
    }

    #[test]
    fn refuses_unrepresented_or_malformed_fields() {
        for (layout85, text) in [
            (false, "{1,2,{{-1},0,{3,0,{5}}}}"),
            (false, "{1,2,{{-1},0,{3,0,{5}}},{{-1},0,{3,0,{8}}}}"),
            (false, "{1,1,{{-1},0,{3,0,{5,8}}}}"),
            (false, "{1,1,{{-1},0,{3,0,{5}}},0}"),
            (false, "{1,1,{{-20},1,{7,2,64,{-31},1,100}}}"),
            (false, "{1,1,{{-20},1,{7,2,2,{-31},1,100}}}"),
            (true, "{2,1,{{-1},0,{4,4,{9},5}},{0}}"),
            (true, "{2,1,{{-1},0,{4,4,{8},2}},{0}}"),
            (true, "{2,1,{{-1},0,{4,0,{5},0}}}"),
            (true, "{2,0,{1,{1,{4,0,{5},0}}}}"),
        ] {
            assert!(
                validate_plaintext(text.as_bytes(), layout85, &|_| None).is_err(),
                "accepted {text}"
            );
        }
    }
}
