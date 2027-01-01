//! Shared `ColorIr` and `StyleValueIr` codecs across CF/1CD brace, Designer XML,
//! and EDT `.mdo` fragments.
//!
//! Covers both `PaletteColor.Color` (`ValueKind::Color`) and `StyleItem.Value`
//! (`ValueKind::StyleValue`: `v8ui:Color`, `v8ui:Font`, `v8ui:Border`) across
//! 8.3.27 (`{3,...}` color / `{7,...}` font) and 8.5.1+ (`{4,...}` color
//! including `pal:` palette entries / `{8,...}` font).

use anyhow::{Result, anyhow, bail};
use ibcmd_1c_vocab::{
    border, palette, spellings, style_item as style_vocab, web_color, windows_color,
};
use ibcmd_format_schema::ProfileId;
use ibcmd_format_schema::form::FORM_WINDOWS_FONTS;
use ibcmd_format_schema::style_item::{
    BORDER_TYPE_UUID, COLOR_TYPE_UUID, DEFAULT_APPEARANCE_UUID, FONT_LINE_HEIGHT_MASK,
    FONT_SCALE_MASK, FONT_TYPE_UUID, PACKED_FONT_MASK, matches_extended_absolute_font,
    matches_zero_mask_absolute_font,
};
use ibcmd_restructure::brace::Brace;
use ibcmd_restructure::brace_list;

use crate::ir::{BorderIr, ColorIr, FontIr, FontKindIr, FontReference, RefResolver, StyleValueIr};
use crate::wire::{as_atom, as_i64, as_list, as_str, item};
use crate::xml_codec::{XmlNode, escape_xml, standard_namespace};

fn as_i32(node: &Brace, label: &str) -> Result<i32> {
    as_atom(node, label)?
        .parse::<i32>()
        .map_err(|_| anyhow!("{label}: expected 32-bit integer"))
}

fn as_bool_code(node: &Brace, label: &str) -> Result<bool> {
    match as_i64(node, label)? {
        0 => Ok(false),
        1 => Ok(true),
        other => bail!("{label}: invalid boolean wire code {other}"),
    }
}

fn parse_bool_text(text: &str, label: &str) -> Result<bool> {
    match text.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => bail!("{label}: invalid boolean `{other}`"),
    }
}

fn stored_uuid(uuid: &str, label: &str) -> Result<String> {
    if !crate::wire::is_uuid(uuid) {
        bail!("{label}: invalid StyleItem UUID");
    }
    Ok(uuid.to_owned())
}

fn style_item_name(uuid: &str, resolver: &dyn RefResolver, label: &str) -> Result<String> {
    let full = resolver
        .name_of(&uuid.to_ascii_lowercase())
        .ok_or_else(|| anyhow!("{label}: unresolved StyleItem uuid `{uuid}`"))?;
    full.strip_prefix("StyleItem.")
        .filter(|name| !name.is_empty() && !name.contains('.'))
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("{label}: `{full}` is not a StyleItem"))
}

fn resolve_style_item_uuid(name: &str, resolver: &dyn RefResolver, label: &str) -> Result<String> {
    let full = format!("StyleItem.{name}");
    resolver
        .uuid_of(&full)
        .map(|u| u.to_ascii_lowercase())
        .ok_or_else(|| anyhow!("{label}: unresolved StyleItem `{full}`"))
}

// ---------------------------------------------------------------------------
// Color: Brace <-> ColorIr
// ---------------------------------------------------------------------------

/// Decodes a 1C color tuple (`{3,<space>,{...}}` or 8.5 `{4,<space>,{...},<kind>}`).
pub fn decode_color_brace(
    node: &Brace,
    _resolver: &dyn RefResolver,
    label: &str,
) -> Result<ColorIr> {
    let fields = as_list(node, label)?;
    let version = as_atom(item(fields, 0, label)?, label)?;
    let space = as_atom(item(fields, 1, label)?, label)?;
    let payload = as_list(item(fields, 2, label)?, label)?;
    let kind = fields.get(3).map(|n| as_atom(n, label)).transpose()?;

    if !matches!((version, fields.len()), ("3", 3) | ("4", 4)) {
        bail!("{label}: invalid color tuple");
    }
    if version == "4" && kind == Some("5") {
        if space != "4" || payload.len() != 1 {
            bail!("{label}: invalid palette tuple");
        }
        let index = u8::try_from(as_i64(item(payload, 0, label)?, label)?)
            .map_err(|_| anyhow!("{label}: invalid palette color index"))?;
        palette::by_index(index)
            .ok_or_else(|| anyhow!("{label}: unknown palette color index {index}"))?;
        return Ok(ColorIr::PaletteIndex(index));
    }
    if !(version == "3" || (version == "4" && kind == Some(space))) {
        bail!("{label}: unsupported color tuple revision `{version}`");
    }

    let color = match (space, payload) {
        ("4", [code]) => match as_atom(code, label)? {
            "0" => ColorIr::Auto,
            "-1" => ColorIr::AutoMinusOne,
            other => bail!("{label}: unsupported automatic color code `{other}`"),
        },
        ("0", [code]) => {
            let bgr = as_i64(code, label)?;
            if !(0..=0xFF_FFFF).contains(&bgr) {
                bail!("{label}: RGB color value {bgr} out of range");
            }
            ColorIr::Rgb {
                r: (bgr & 0xff) as u8,
                g: ((bgr >> 8) & 0xff) as u8,
                b: ((bgr >> 16) & 0xff) as u8,
            }
        }
        ("1", [code]) => ColorIr::WindowsCode(as_i32(code, label)?),
        ("2", [code]) => ColorIr::WebCode(as_i32(code, label)?),
        ("3", [code]) => ColorIr::StyleCode(as_i32(code, label)?),
        ("3", [zero, uuid]) if as_atom(zero, label)? == "0" => {
            ColorIr::StyleUuid(stored_uuid(as_atom(uuid, label)?, label)?)
        }
        _ => bail!("{label}: unsupported color space `{space}`"),
    };
    validate_color_code(&color)?;
    Ok(color)
}

fn validate_color_code(color: &ColorIr) -> Result<()> {
    match color {
        ColorIr::StyleCode(code) if style_vocab::color_by_code(*code).is_none() => {
            bail!("unknown style color code {code}")
        }
        ColorIr::WindowsCode(code) if windows_color::by_code(*code).is_none() => {
            bail!("unknown Windows color code {code}")
        }
        ColorIr::WebCode(code) if web_color::by_code(*code).is_none() => {
            bail!("unknown web color code {code}")
        }
        _ => Ok(()),
    }
}

/// Encodes [`ColorIr`] into `{3,<space>,{...}}` (`V8_3_27`) or
/// `{4,<space>,{...},<kind>}` (`V8_5_1` / `V8_5_4`).
pub fn encode_color_brace(
    color: &ColorIr,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    validate_color_code(color)?;
    let wrap = |space: i64, payload: Brace| -> Brace {
        match profile {
            ProfileId::V8_3_27 => brace_list![Brace::num(3), Brace::num(space), payload],
            ProfileId::V8_5_1 | ProfileId::V8_5_4 => {
                brace_list![Brace::num(4), Brace::num(space), payload, Brace::num(space)]
            }
        }
    };
    match color {
        ColorIr::StyleUuid(uuid) => Ok(wrap(
            3,
            brace_list![Brace::num(0), Brace::Atom(stored_uuid(uuid, label)?)],
        )),
        ColorIr::StyleCode(code) => Ok(wrap(3, brace_list![Brace::num(i64::from(*code))])),
        ColorIr::WindowsCode(code) => Ok(wrap(1, brace_list![Brace::num(i64::from(*code))])),
        ColorIr::WebCode(code) => Ok(wrap(2, brace_list![Brace::num(i64::from(*code))])),
        ColorIr::PaletteIndex(index) => {
            if profile < ProfileId::V8_5_1 || palette::by_index(*index).is_none() {
                bail!("{label}: invalid palette color index {index} for {profile:?}");
            }
            Ok(brace_list![
                Brace::num(4),
                Brace::num(4),
                brace_list![Brace::num(i64::from(*index))],
                Brace::num(5)
            ])
        }
        ColorIr::Auto => Ok(wrap(4, brace_list![Brace::num(0)])),
        ColorIr::AutoMinusOne => Ok(wrap(4, brace_list![Brace::num(-1)])),
        ColorIr::Rgb { r, g, b } => {
            let bgr = (i64::from(*b) << 16) | (i64::from(*g) << 8) | i64::from(*r);
            Ok(wrap(0, brace_list![Brace::num(bgr)]))
        }
        ColorIr::Windows(name) => {
            let code = windows_color::by_name(name)
                .ok_or_else(|| anyhow!("{label}: unknown Windows color `{name}`"))?;
            Ok(wrap(1, brace_list![Brace::num(i64::from(code))]))
        }
        ColorIr::Web(name) => {
            let code = web_color::by_name(name)
                .ok_or_else(|| anyhow!("{label}: unknown web color `{name}`"))?;
            Ok(wrap(2, brace_list![Brace::num(i64::from(code))]))
        }
        ColorIr::Style(name) => {
            if let Some(item) = style_vocab::color_by_name(name) {
                Ok(wrap(3, brace_list![Brace::num(i64::from(item.code))]))
            } else {
                let uuid = resolve_style_item_uuid(name, resolver, label)?;
                Ok(wrap(3, brace_list![Brace::num(0), Brace::uuid(&uuid)]))
            }
        }
        ColorIr::Palette(name) => {
            if profile < ProfileId::V8_5_1 {
                bail!("{label}: palette color `pal:{name}` requires profile V8_5_1+");
            }
            let index = palette::index_of(name)
                .ok_or_else(|| anyhow!("{label}: unknown palette color `{name}`"))?;
            Ok(brace_list![
                Brace::num(4),
                Brace::num(4),
                brace_list![Brace::num(i64::from(index))],
                Brace::num(5),
            ])
        }
    }
}

// ---------------------------------------------------------------------------
// Color: Designer XML & EDT <-> ColorIr
// ---------------------------------------------------------------------------

pub fn decode_color_designer(text: &str, label: &str) -> Result<ColorIr> {
    let spelled = text.trim();
    if spelled == "auto" {
        return Ok(ColorIr::Auto);
    }
    if let Some(hex) = spelled.strip_prefix('#') {
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            bail!("{label}: invalid RGB color `{spelled}`");
        }
        let r = u8::from_str_radix(&hex[0..2], 16)
            .map_err(|_| anyhow!("{label}: invalid RGB color `{spelled}`"))?;
        let g = u8::from_str_radix(&hex[2..4], 16)
            .map_err(|_| anyhow!("{label}: invalid RGB color `{spelled}`"))?;
        let b = u8::from_str_radix(&hex[4..6], 16)
            .map_err(|_| anyhow!("{label}: invalid RGB color `{spelled}`"))?;
        return Ok(ColorIr::Rgb { r, g, b });
    }
    if let Some(name) = spelled.strip_prefix("web:") {
        if web_color::by_name(name).is_none() {
            bail!("{label}: unknown web color `{spelled}`");
        }
        return Ok(ColorIr::Web(name.to_owned()));
    }
    if let Some(name) = spelled.strip_prefix("win:") {
        if windows_color::by_name(name).is_none() {
            bail!("{label}: unknown Windows color `{spelled}`");
        }
        return Ok(ColorIr::Windows(name.to_owned()));
    }
    if let Some(name) = spelled.strip_prefix("pal:") {
        if palette::index_of(name).is_none() {
            bail!("{label}: unknown palette color `{spelled}`");
        }
        return Ok(ColorIr::Palette(name.to_owned()));
    }
    if let Some(name) = spelled.strip_prefix("style:")
        && !name.is_empty()
    {
        return Ok(ColorIr::Style(name.to_owned()));
    }
    bail!("{label}: unsupported color `{spelled}`")
}

pub fn encode_color_designer(color: &ColorIr, resolver: &dyn RefResolver) -> Result<String> {
    match color {
        ColorIr::Rgb { r, g, b } => Ok(format!("#{r:02X}{g:02X}{b:02X}")),
        _ => color_reference(color, resolver, false),
    }
}

fn color_reference(color: &ColorIr, resolver: &dyn RefResolver, edt: bool) -> Result<String> {
    let (xml_prefix, edt_prefix, name) = match color {
        ColorIr::Auto | ColorIr::AutoMinusOne => {
            return Ok(if edt { "Auto" } else { "auto" }.to_owned());
        }
        ColorIr::Rgb { .. } => bail!("RGB is not a color reference"),
        ColorIr::StyleUuid(uuid) => ("style", "Style", style_item_name(uuid, resolver, "color")?),
        ColorIr::StyleCode(code) => (
            "style",
            "Style",
            style_vocab::color_by_code(*code)
                .ok_or_else(|| anyhow!("unknown style color code {code}"))?
                .name
                .to_owned(),
        ),
        ColorIr::WebCode(code) => (
            "web",
            "Web",
            web_color::by_code(*code)
                .ok_or_else(|| anyhow!("unknown web color code {code}"))?
                .to_owned(),
        ),
        ColorIr::WindowsCode(code) => (
            "win",
            "Windows",
            windows_color::by_code(*code)
                .ok_or_else(|| anyhow!("unknown Windows color code {code}"))?
                .to_owned(),
        ),
        ColorIr::PaletteIndex(index) => (
            "pal",
            "Palette",
            palette::by_index(*index)
                .ok_or_else(|| anyhow!("unknown palette color index {index}"))?
                .to_owned(),
        ),
        ColorIr::Web(name) => ("web", "Web", name.clone()),
        ColorIr::Windows(name) => ("win", "Windows", name.clone()),
        ColorIr::Style(name) => ("style", "Style", name.clone()),
        ColorIr::Palette(name) => ("pal", "Palette", name.clone()),
    };
    Ok(if edt {
        format!("{edt_prefix}.{name}")
    } else {
        format!("{xml_prefix}:{name}")
    })
}

fn parse_rgb_component(node: &XmlNode, label: &str) -> Result<u8> {
    node.text
        .trim()
        .parse::<u8>()
        .map_err(|_| anyhow!("{label}: invalid RGB component `{}`", node.text.trim()))
}

pub fn decode_color_edt(node: &XmlNode, label: &str) -> Result<ColorIr> {
    let xsi = node
        .xsi_type_attr()
        .ok_or_else(|| anyhow!("{label}: EDT color element missing xsi:type"))?;
    match xsi {
        "core:ColorDef" => {
            let (mut r, mut g, mut b) = (0u8, 0u8, 0u8);
            for child in &node.children {
                match child.local.as_str() {
                    "red" => r = parse_rgb_component(child, label)?,
                    "green" => g = parse_rgb_component(child, label)?,
                    "blue" => b = parse_rgb_component(child, label)?,
                    other => bail!("{label}: unexpected child <{other}> in core:ColorDef"),
                }
            }
            Ok(ColorIr::Rgb { r, g, b })
        }
        "core:ColorRef" => {
            if node.children.len() != 1 || node.children[0].local != "color" {
                bail!("{label}: core:ColorRef must contain exactly one <color> child");
            }
            let raw = node.children[0].text.trim();
            if raw == "Auto" {
                return Ok(ColorIr::Auto);
            }
            if let Some(name) = raw.strip_prefix("Palette.") {
                if palette::index_of(name).is_none() {
                    bail!("{label}: unknown EDT palette color `{raw}`");
                }
                return Ok(ColorIr::Palette(name.to_owned()));
            }
            if let Some(name) = raw.strip_prefix("Web.") {
                if web_color::by_name(name).is_none() {
                    bail!("{label}: unknown EDT web color `{raw}`");
                }
                return Ok(ColorIr::Web(name.to_owned()));
            }
            if let Some(name) = raw.strip_prefix("Windows.") {
                if windows_color::by_name(name).is_none() {
                    bail!("{label}: unknown EDT Windows color `{raw}`");
                }
                return Ok(ColorIr::Windows(name.to_owned()));
            }
            if let Some(name) = raw.strip_prefix("Style.")
                && !name.is_empty()
            {
                return Ok(ColorIr::Style(name.to_owned()));
            }
            bail!("{label}: unsupported EDT color reference `{raw}`")
        }
        other => bail!("{label}: unsupported EDT color xsi:type `{other}`"),
    }
}

pub fn encode_color_edt(
    color: &ColorIr,
    tag: &str,
    indent: &str,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<String> {
    let mut out = String::new();
    match color {
        ColorIr::Rgb { r, g, b } => {
            if *r == 0 && *g == 0 && *b == 0 {
                out.push_str(&format!("{indent}<{tag} xsi:type=\"core:ColorDef\"/>{eol}"));
            } else {
                out.push_str(&format!("{indent}<{tag} xsi:type=\"core:ColorDef\">{eol}"));
                if *r != 0 {
                    out.push_str(&format!("{indent}  <red>{r}</red>{eol}"));
                }
                if *g != 0 {
                    out.push_str(&format!("{indent}  <green>{g}</green>{eol}"));
                }
                if *b != 0 {
                    out.push_str(&format!("{indent}  <blue>{b}</blue>{eol}"));
                }
                out.push_str(&format!("{indent}</{tag}>{eol}"));
            }
        }
        _ => {
            let ref_name = color_reference(color, resolver, true)?;
            out.push_str(&format!("{indent}<{tag} xsi:type=\"core:ColorRef\">{eol}"));
            out.push_str(&format!(
                "{indent}  <color>{}</color>{eol}",
                escape_xml(&ref_name)
            ));
            out.push_str(&format!("{indent}</{tag}>{eol}"));
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Font: Brace <-> FontIr
// ---------------------------------------------------------------------------

fn decode_font_height(node: &Brace, label: &str) -> Result<i64> {
    let tenths = as_i64(node, label)?;
    if tenths % 10 != 0 {
        bail!("{label}: font height {tenths} is not whole points");
    }
    Ok(tenths / 10)
}

fn decode_font_bold(node: &Brace, label: &str) -> Result<bool> {
    match as_atom(node, label)? {
        "700" => Ok(true),
        "400" => Ok(false),
        other => bail!("{label}: unknown font weight `{other}`"),
    }
}

pub fn decode_font_brace(node: &Brace, _resolver: &dyn RefResolver, label: &str) -> Result<FontIr> {
    let fields = as_list(node, label)?;
    let rev = as_atom(item(fields, 0, label)?, label)?;
    if !matches!(rev, "7" | "8") {
        bail!("{label}: unsupported font revision `{rev}`");
    }
    let kind = as_atom(item(fields, 1, label)?, label)?;
    if kind == "0" {
        let mask = as_atom(item(fields, 2, label)?, label)?;
        let explicit_zero_line_height = match mask {
            "575" => false,
            "0" if matches_zero_mask_absolute_font(fields.iter().map(Brace::as_atom)) => false,
            "831" => {
                if !matches_extended_absolute_font(fields.iter().map(Brace::as_atom)) {
                    bail!("{label}: unsupported absolute font lineHeight layout or value");
                }
                true
            }
            _ => bail!("{label}: unsupported absolute font mask"),
        };
        return Ok(FontIr {
            explicit_zero_line_height,
            kind: FontKindIr::Absolute,
            reference: None,
            face_name: Some(as_str(item(fields, 16, label)?, label)?.replace("\r\n", "\n")),
            height: Some(decode_font_height(item(fields, 3, label)?, label)?),
            bold: Some(decode_font_bold(item(fields, 7, label)?, label)?),
            italic: Some(as_bool_code(item(fields, 8, label)?, label)?),
            underline: Some(as_bool_code(item(fields, 9, label)?, label)?),
            strikeout: Some(as_bool_code(item(fields, 10, label)?, label)?),
            scale: Some(as_i64(item(fields, 18, label)?, label)?),
        });
    }

    let mask = as_i64(item(fields, 2, label)?, label)?;
    if mask & FONT_LINE_HEIGHT_MASK != 0 {
        bail!("{label}: unsupported lineHeight for font kind {kind}");
    }
    if mask & !PACKED_FONT_MASK != 0 {
        bail!("{label}: unsupported packed font mask {mask}");
    }
    let mut pos = 3usize;
    let (font_kind, reference) = match kind {
        "1" => {
            let slot = as_list(item(fields, pos, label)?, label)?;
            pos += 1;
            let [code] = slot else {
                bail!("{label}: invalid WindowsFont reference slot");
            };
            (
                FontKindIr::WindowsFont,
                Some(FontReference::WindowsCode(as_i32(code, label)?)),
            )
        }
        "2" => {
            let slot = as_list(item(fields, pos, label)?, label)?;
            pos += 1;
            let reference = match slot {
                [code] => FontReference::StyleCode(as_i32(code, label)?),
                [zero, uuid] if as_atom(zero, label)? == "0" => {
                    FontReference::StyleUuid(stored_uuid(as_atom(uuid, label)?, label)?)
                }
                _ => bail!("{label}: unsupported StyleItem font reference"),
            };
            (FontKindIr::StyleItem, Some(reference))
        }
        "3" => (FontKindIr::AutoFont, None),
        other => bail!("{label}: unknown font kind `{other}`"),
    };

    if let Some(reference) = &reference {
        validate_font_code(reference)?;
    }
    let mut take = |bit: u32| -> Result<Option<&Brace>> {
        if mask & (1i64 << bit) == 0 {
            return Ok(None);
        }
        let node = item(fields, pos, label)?;
        pos += 1;
        Ok(Some(node))
    };

    let height = take(1)?.map(|n| decode_font_height(n, label)).transpose()?;
    let bold = take(2)?.map(|n| decode_font_bold(n, label)).transpose()?;
    let italic = take(3)?.map(|n| as_bool_code(n, label)).transpose()?;
    let underline = take(4)?.map(|n| as_bool_code(n, label)).transpose()?;
    let strikeout = take(5)?.map(|n| as_bool_code(n, label)).transpose()?;
    let face_name = take(0)?
        .map(|n| Ok::<_, anyhow::Error>(as_str(n, label)?.replace("\r\n", "\n")))
        .transpose()?;

    let [marker, stored_scale] = &fields[pos..] else {
        bail!("{label}: expected exactly a font tail marker and scale");
    };
    if as_atom(marker, label)? != "1" {
        bail!("{label}: unexpected font tail marker");
    }
    let scale = if mask & FONT_SCALE_MASK != 0 {
        Some(as_i64(stored_scale, label)?)
    } else {
        if as_atom(stored_scale, label)? != "100" {
            bail!("{label}: expected implicit font scale 100");
        }
        None
    };

    Ok(FontIr {
        explicit_zero_line_height: false,
        kind: font_kind,
        reference,
        face_name,
        height,
        bold,
        italic,
        underline,
        strikeout,
        scale,
    })
}

fn validate_font_code(reference: &FontReference) -> Result<()> {
    match reference {
        FontReference::StyleCode(code)
            if *code != 0 && style_vocab::font_by_code(*code).is_none() =>
        {
            bail!("unknown style font code {code}")
        }
        FontReference::WindowsCode(code)
            if !FORM_WINDOWS_FONTS
                .iter()
                .any(|(id, _)| id.parse() == Ok(*code)) =>
        {
            bail!("unknown Windows font code {code}")
        }
        _ => Ok(()),
    }
}

pub fn encode_font_brace(
    font: &FontIr,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    if let Some(reference) = &font.reference {
        validate_font_code(reference)?;
    }
    let rev = match profile {
        ProfileId::V8_3_27 => 7i64,
        ProfileId::V8_5_1 | ProfileId::V8_5_4 => 8i64,
    };
    if font.explicit_zero_line_height && (rev != 8 || font.kind != FontKindIr::Absolute) {
        bail!("{label}: lineHeight requires an 8.5 absolute font");
    }
    if font.kind == FontKindIr::Absolute {
        let face_name = font
            .face_name
            .as_deref()
            .ok_or_else(|| anyhow!("{label}: Absolute font missing faceName"))?;
        let height = font
            .height
            .ok_or_else(|| anyhow!("{label}: Absolute font missing height"))?
            * 10;
        let bold = font
            .bold
            .ok_or_else(|| anyhow!("{label}: Absolute font missing bold"))?;
        let italic = font
            .italic
            .ok_or_else(|| anyhow!("{label}: Absolute font missing italic"))?;
        let underline = font
            .underline
            .ok_or_else(|| anyhow!("{label}: Absolute font missing underline"))?;
        let strikeout = font
            .strikeout
            .ok_or_else(|| anyhow!("{label}: Absolute font missing strikeout"))?;
        let scale = font
            .scale
            .ok_or_else(|| anyhow!("{label}: Absolute font missing scale"))?;
        let mask = if font.explicit_zero_line_height {
            831
        } else {
            575
        };
        let mut items = vec![
            Brace::num(rev),
            Brace::num(0),
            Brace::num(mask),
            Brace::num(height),
            Brace::num(0),
            Brace::num(0),
            Brace::num(0),
            Brace::num(if bold { 700 } else { 400 }),
            Brace::flag(italic),
            Brace::flag(underline),
            Brace::flag(strikeout),
            Brace::num(0),
            Brace::num(0),
            Brace::num(0),
            Brace::num(0),
            Brace::num(0),
            Brace::str(face_name),
            Brace::num(1),
            Brace::num(scale),
        ];
        if rev == 8 {
            items.push(Brace::num(0));
        }
        return Ok(Brace::List(items));
    }

    let (kind_code, slot) = match font.kind {
        FontKindIr::WindowsFont => {
            let code = match &font.reference {
                Some(FontReference::WindowsCode(code)) => *code,
                Some(FontReference::Name(name)) => FORM_WINDOWS_FONTS
                    .iter()
                    .find_map(|(id, n)| (*n == name).then_some(*id))
                    .ok_or_else(|| anyhow!("{label}: unknown Windows font {name}"))?
                    .parse()?,
                _ => bail!("{label}: invalid WindowsFont reference"),
            };
            (1i64, Some(brace_list![Brace::num(i64::from(code))]))
        }
        FontKindIr::StyleItem => {
            let slot = match &font.reference {
                Some(FontReference::StyleCode(code)) => brace_list![Brace::num(i64::from(*code))],
                Some(FontReference::StyleUuid(uuid)) => {
                    brace_list![Brace::num(0), Brace::Atom(stored_uuid(uuid, label)?)]
                }
                Some(FontReference::Name(name)) if name == "0" => brace_list![Brace::num(0)],
                Some(FontReference::Name(reference)) => {
                    let name = reference.strip_prefix("style:").ok_or_else(|| {
                        anyhow!("{label}: invalid StyleItem font ref {reference}")
                    })?;
                    if let Some(item) = style_vocab::font_by_name(name) {
                        brace_list![Brace::num(i64::from(item.code))]
                    } else {
                        let uuid = resolve_style_item_uuid(name, resolver, label)?;
                        brace_list![Brace::num(0), Brace::uuid(&uuid)]
                    }
                }
                _ => bail!("{label}: invalid StyleItem font reference"),
            };
            (2i64, Some(slot))
        }
        FontKindIr::AutoFont => {
            if font.reference.is_some() {
                bail!("{label}: AutoFont cannot carry ref");
            }
            (3i64, None)
        }
        FontKindIr::Absolute => unreachable!(),
    };

    let mut mask = 0i64;
    let mut values: Vec<Brace> = Vec::new();
    if let Some(h) = font.height {
        mask |= 1 << 1;
        values.push(Brace::num(h * 10));
    }
    if let Some(b) = font.bold {
        mask |= 1 << 2;
        values.push(Brace::num(if b { 700 } else { 400 }));
    }
    if let Some(i) = font.italic {
        mask |= 1 << 3;
        values.push(Brace::flag(i));
    }
    if let Some(u) = font.underline {
        mask |= 1 << 4;
        values.push(Brace::flag(u));
    }
    if let Some(s) = font.strikeout {
        mask |= 1 << 5;
        values.push(Brace::flag(s));
    }
    if let Some(face) = &font.face_name {
        mask |= 1 << 0;
        values.push(Brace::str(face));
    }
    let scale = match font.scale {
        Some(s) => {
            mask |= FONT_SCALE_MASK;
            s
        }
        None => 100,
    };

    let mut out = vec![Brace::num(rev), Brace::num(kind_code), Brace::num(mask)];
    if let Some(slot) = slot {
        out.push(slot);
    }
    out.extend(values);
    out.push(Brace::num(1));
    out.push(Brace::num(scale));
    Ok(Brace::List(out))
}

// ---------------------------------------------------------------------------
// Font: Designer XML & EDT <-> FontIr
// ---------------------------------------------------------------------------

fn decode_font_designer(
    node: &XmlNode,
    ancestor_namespaces: &[&[(String, String)]],
    profile: ProfileId,
    label: &str,
) -> Result<FontIr> {
    let mut kind: Option<FontKindIr> = None;
    let mut reference = None;
    let mut face_name = None;
    let mut height = None;
    let mut bold = None;
    let mut italic = None;
    let mut underline = None;
    let mut strikeout = None;
    let mut scale = None;
    let mut explicit_zero_line_height = false;

    for (key, value) in &node.attrs {
        match key.as_str() {
            key if is_designer_type_attr(key, node, ancestor_namespaces) => {}
            "kind" => {
                kind = Some(match value.as_str() {
                    "Absolute" => FontKindIr::Absolute,
                    "WindowsFont" => FontKindIr::WindowsFont,
                    "StyleItem" => FontKindIr::StyleItem,
                    "AutoFont" => FontKindIr::AutoFont,
                    other => bail!("{label}: unsupported font kind `{other}`"),
                });
            }
            "ref" => reference = Some(FontReference::Name(value.clone())),
            "faceName" => face_name = Some(value.clone()),
            "height" => {
                height = Some(
                    value
                        .trim()
                        .parse::<i64>()
                        .map_err(|_| anyhow!("{label}: invalid font height `{value}`"))?,
                );
            }
            "bold" => bold = Some(parse_bool_text(value, label)?),
            "italic" => italic = Some(parse_bool_text(value, label)?),
            "underline" => underline = Some(parse_bool_text(value, label)?),
            "strikeout" => strikeout = Some(parse_bool_text(value, label)?),
            "lineHeight" => {
                if value != "0" || profile == ProfileId::V8_3_27 {
                    bail!("{label}: unsupported lineHeight `{value}` for {profile:?}");
                }
                explicit_zero_line_height = true;
            }
            "scale" => {
                scale = Some(
                    value
                        .trim()
                        .parse::<i64>()
                        .map_err(|_| anyhow!("{label}: invalid font scale `{value}`"))?,
                );
            }
            other => bail!("{label}: unsupported font attribute `{other}`"),
        }
    }

    if explicit_zero_line_height && kind != Some(FontKindIr::Absolute) {
        bail!("{label}: lineHeight requires an absolute font");
    }
    let kind = match kind {
        Some(k) => k,
        None if reference.is_none()
            && face_name.is_none()
            && height.is_none()
            && bold.is_none()
            && italic.is_none()
            && underline.is_none()
            && strikeout.is_none()
            && scale.is_none() =>
        {
            FontKindIr::AutoFont
        }
        None => bail!("{label}: Font missing kind attribute"),
    };

    if kind == FontKindIr::Absolute
        && (reference.is_some()
            || face_name.is_none()
            || height.is_none()
            || bold.is_none()
            || italic.is_none()
            || underline.is_none()
            || strikeout.is_none()
            || scale.is_none())
    {
        bail!(
            "{label}: Absolute font requires faceName/height/bold/italic/underline/strikeout/scale"
        );
    }

    Ok(FontIr {
        explicit_zero_line_height,
        kind,
        reference,
        face_name,
        height,
        bold,
        italic,
        underline,
        strikeout,
        scale,
    })
}

fn font_name(reference: &FontReference, resolver: &dyn RefResolver) -> Result<String> {
    Ok(match reference {
        FontReference::Name(name) => name.clone(),
        FontReference::StyleUuid(uuid) => {
            format!("style:{}", style_item_name(uuid, resolver, "font")?)
        }
        FontReference::StyleCode(0) => "0".to_owned(),
        FontReference::StyleCode(code) => {
            spellings::style_font(*code).ok_or_else(|| anyhow!("unknown style font code {code}"))?
        }
        FontReference::WindowsCode(code) => {
            let id = code.to_string();
            FORM_WINDOWS_FONTS
                .iter()
                .find_map(|(n, name)| (*n == id).then(|| (*name).to_owned()))
                .ok_or_else(|| anyhow!("unknown Windows font code {code}"))?
        }
    })
}

fn encode_font_designer(font: &FontIr, tag: &str, resolver: &dyn RefResolver) -> Result<XmlNode> {
    let mut attrs = vec![("xsi:type".to_owned(), "v8ui:Font".to_owned())];
    if let Some(ref_val) = &font.reference {
        attrs.push(("ref".to_owned(), font_name(ref_val, resolver)?));
    }
    if let Some(face) = &font.face_name {
        attrs.push(("faceName".to_owned(), face.clone()));
    }
    if let Some(h) = font.height {
        attrs.push(("height".to_owned(), h.to_string()));
    }
    if let Some(b) = font.bold {
        attrs.push(("bold".to_owned(), b.to_string()));
    }
    if let Some(i) = font.italic {
        attrs.push(("italic".to_owned(), i.to_string()));
    }
    if let Some(u) = font.underline {
        attrs.push(("underline".to_owned(), u.to_string()));
    }
    if let Some(s) = font.strikeout {
        attrs.push(("strikeout".to_owned(), s.to_string()));
    }
    let kind_str = match font.kind {
        FontKindIr::Absolute => "Absolute",
        FontKindIr::WindowsFont => "WindowsFont",
        FontKindIr::StyleItem => "StyleItem",
        FontKindIr::AutoFont => "AutoFont",
    };
    attrs.push(("kind".to_owned(), kind_str.to_owned()));
    if let Some(s) = font.scale {
        attrs.push(("scale".to_owned(), s.to_string()));
    }
    Ok(XmlNode {
        local: tag.to_owned(),
        attrs,
        ..Default::default()
    })
}

fn parse_edt_font_height(raw: &str, label: &str) -> Result<i64> {
    let trimmed = raw.trim();
    let int_part = trimmed.strip_suffix(".0").unwrap_or(trimmed);
    int_part
        .parse::<i64>()
        .map_err(|_| anyhow!("{label}: invalid EDT font height `{trimmed}`"))
}

fn decode_font_edt(inner: &XmlNode, label: &str) -> Result<FontIr> {
    let xsi = inner
        .xsi_type_attr()
        .ok_or_else(|| anyhow!("{label}: EDT font element missing xsi:type"))?;
    match xsi {
        "core:FontDef" => {
            let mut face_name = None;
            let mut height = None;
            let mut bold = false;
            let mut italic = false;
            let mut underline = false;
            let mut strikeout = false;
            let mut scale = 100i64;
            for child in &inner.children {
                match child.local.as_str() {
                    "faceName" => face_name = Some(child.text.clone()),
                    "height" => height = Some(parse_edt_font_height(&child.text, label)?),
                    "bold" => bold = parse_bool_text(&child.text, label)?,
                    "italic" => italic = parse_bool_text(&child.text, label)?,
                    "underline" => underline = parse_bool_text(&child.text, label)?,
                    "strikeout" => strikeout = parse_bool_text(&child.text, label)?,
                    "scale" => {
                        scale = child
                            .text
                            .trim()
                            .parse::<i64>()
                            .map_err(|_| anyhow!("{label}: invalid EDT font scale"))?;
                    }
                    other => bail!("{label}: unexpected child <{other}> in core:FontDef"),
                }
            }
            Ok(FontIr {
                explicit_zero_line_height: false,
                kind: FontKindIr::Absolute,
                reference: None,
                face_name: Some(
                    face_name.ok_or_else(|| anyhow!("{label}: core:FontDef missing <faceName>"))?,
                ),
                height: Some(
                    height.ok_or_else(|| anyhow!("{label}: core:FontDef missing <height>"))?,
                ),
                bold: Some(bold),
                italic: Some(italic),
                underline: Some(underline),
                strikeout: Some(strikeout),
                scale: Some(scale),
            })
        }
        "core:FontRef" => {
            let mut font_ref: Option<String> = None;
            let mut face_name = None;
            let mut height = None;
            let mut bold = None;
            let mut italic = None;
            let mut underline = None;
            let mut strikeout = None;
            let mut scale = None;
            for child in &inner.children {
                match child.local.as_str() {
                    "font" => font_ref = Some(child.text.trim().to_owned()),
                    "faceName" => face_name = Some(child.text.clone()),
                    "height" => height = Some(parse_edt_font_height(&child.text, label)?),
                    "bold" => bold = Some(parse_bool_text(&child.text, label)?),
                    "italic" => italic = Some(parse_bool_text(&child.text, label)?),
                    "underline" => underline = Some(parse_bool_text(&child.text, label)?),
                    "strikeout" => strikeout = Some(parse_bool_text(&child.text, label)?),
                    "scale" => {
                        scale = Some(
                            child
                                .text
                                .trim()
                                .parse::<i64>()
                                .map_err(|_| anyhow!("{label}: invalid EDT font scale"))?,
                        );
                    }
                    other => bail!("{label}: unexpected child <{other}> in core:FontRef"),
                }
            }
            let (kind, reference) = match font_ref.as_deref() {
                None | Some("Auto") => (FontKindIr::AutoFont, None),
                Some(raw) if raw.starts_with("Style.") => (
                    FontKindIr::StyleItem,
                    Some(format!("style:{}", &raw["Style.".len()..])),
                ),
                Some(raw) if raw.starts_with("System.") => (
                    FontKindIr::WindowsFont,
                    Some(format!("sys:{}", &raw["System.".len()..])),
                ),
                Some(other) => bail!("{label}: unsupported EDT font ref `{other}`"),
            };
            Ok(FontIr {
                explicit_zero_line_height: false,
                kind,
                reference: reference.map(FontReference::Name),
                face_name,
                height,
                bold,
                italic,
                underline,
                strikeout,
                scale,
            })
        }
        other => bail!("{label}: unsupported EDT font xsi:type `{other}`"),
    }
}

fn encode_font_edt(
    font: &FontIr,
    indent: &str,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<String> {
    let mut out = String::new();
    match font.kind {
        FontKindIr::Absolute => {
            out.push_str(&format!("{indent}<value xsi:type=\"core:FontDef\">{eol}"));
            if let Some(face) = &font.face_name {
                out.push_str(&format!(
                    "{indent}  <faceName>{}</faceName>{eol}",
                    escape_xml(face)
                ));
            }
            if let Some(h) = font.height {
                out.push_str(&format!("{indent}  <height>{h}.0</height>{eol}"));
            }
            for (name, val) in [
                ("bold", font.bold),
                ("italic", font.italic),
                ("underline", font.underline),
                ("strikeout", font.strikeout),
            ] {
                if val == Some(true) {
                    out.push_str(&format!("{indent}  <{name}>true</{name}>{eol}"));
                }
            }
            if let Some(s) = font.scale
                && s != 100
            {
                out.push_str(&format!("{indent}  <scale>{s}</scale>{eol}"));
            }
            out.push_str(&format!("{indent}</value>{eol}"));
        }
        FontKindIr::WindowsFont | FontKindIr::StyleItem | FontKindIr::AutoFont => {
            let mut body = String::new();
            if let Some(reference) = &font.reference {
                let reference = font_name(reference, resolver)?;
                let edt_ref = if let Some(name) = reference.strip_prefix("style:") {
                    format!("Style.{name}")
                } else if let Some(name) = reference.strip_prefix("sys:") {
                    format!("System.{name}")
                } else {
                    reference.clone()
                };
                body.push_str(&format!(
                    "{indent}  <font>{}</font>{eol}",
                    escape_xml(&edt_ref)
                ));
            }
            if let Some(face) = &font.face_name {
                body.push_str(&format!(
                    "{indent}  <faceName>{}</faceName>{eol}",
                    escape_xml(face)
                ));
            }
            if let Some(h) = font.height {
                body.push_str(&format!("{indent}  <height>{h}.0</height>{eol}"));
            }
            for (name, val) in [
                ("bold", font.bold),
                ("italic", font.italic),
                ("underline", font.underline),
                ("strikeout", font.strikeout),
            ] {
                if let Some(b) = val {
                    body.push_str(&format!(
                        "{indent}  <{name}>{}</{name}>{eol}",
                        if b { "true" } else { "false" }
                    ));
                }
            }
            if let Some(s) = font.scale {
                body.push_str(&format!("{indent}  <scale>{s}</scale>{eol}"));
            }
            if body.is_empty() {
                out.push_str(&format!("{indent}<value xsi:type=\"core:FontRef\"/>{eol}"));
            } else {
                out.push_str(&format!("{indent}<value xsi:type=\"core:FontRef\">{eol}"));
                out.push_str(&body);
                out.push_str(&format!("{indent}</value>{eol}"));
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Border: Brace / Designer XML / EDT <-> BorderIr
// ---------------------------------------------------------------------------

pub fn decode_border_brace(node: &Brace, label: &str) -> Result<BorderIr> {
    let fields = as_list(node, label)?;
    let style_code = as_i64(item(fields, 3, label)?, label)?;
    let style = border::control_border_name(style_code)
        .ok_or_else(|| anyhow!("{label}: unknown border style code {style_code}"))?;
    let width = as_i64(item(fields, 4, label)?, label)?;
    Ok(BorderIr {
        style: style.to_owned(),
        width,
    })
}

pub fn encode_border_brace(border_ir: &BorderIr, label: &str) -> Result<Brace> {
    let code = border::control_border_code(&border_ir.style)
        .ok_or_else(|| anyhow!("{label}: unknown border style `{}`", border_ir.style))?;
    Ok(brace_list![
        Brace::num(3),
        Brace::num(0),
        brace_list![Brace::num(0)],
        Brace::num(code),
        Brace::num(border_ir.width),
        Brace::num(0),
        Brace::atom(DEFAULT_APPEARANCE_UUID),
    ])
}

fn decode_border_designer(node: &XmlNode, label: &str) -> Result<BorderIr> {
    let style = match node.child_text("style").map(str::trim) {
        None | Some("") => "WithoutBorder",
        Some(name) => {
            if border::control_border_code(name).is_none() {
                bail!("{label}: unknown border style `{name}`");
            }
            name
        }
    };
    let width = node
        .attr("width")
        .unwrap_or("1")
        .trim()
        .parse::<i64>()
        .map_err(|_| anyhow!("{label}: invalid border width"))?;
    Ok(BorderIr {
        style: style.to_owned(),
        width,
    })
}

fn encode_border_designer(border_ir: &BorderIr, tag: &str) -> XmlNode {
    XmlNode {
        local: tag.to_owned(),
        attrs: vec![
            ("xsi:type".to_owned(), "v8ui:Border".to_owned()),
            ("width".to_owned(), border_ir.width.to_string()),
        ],
        children: vec![XmlNode {
            local: "style".to_owned(),
            prefix: "v8ui".to_owned(),
            attrs: vec![("xsi:type".to_owned(), "v8ui:ControlBorderType".to_owned())],
            text: border_ir.style.clone(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn decode_border_edt(inner: &XmlNode, label: &str) -> Result<BorderIr> {
    let xsi = inner
        .xsi_type_attr()
        .ok_or_else(|| anyhow!("{label}: EDT border element missing xsi:type"))?;
    if xsi != "core:BorderDef" {
        bail!("{label}: unsupported EDT border xsi:type `{xsi}`");
    }
    let mut style = "WithoutBorder".to_owned();
    let mut width = 0i64;
    for child in &inner.children {
        match child.local.as_str() {
            "style" => {
                let name = child.text.trim();
                if border::control_border_code(name).is_none() {
                    bail!("{label}: unknown EDT border style `{name}`");
                }
                style = name.to_owned();
            }
            "width" => {
                width = child
                    .text
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| anyhow!("{label}: invalid EDT border width"))?;
            }
            other => bail!("{label}: unexpected child <{other}> in core:BorderDef"),
        }
    }
    Ok(BorderIr { style, width })
}

fn encode_border_edt(border_ir: &BorderIr, indent: &str, eol: &str) -> String {
    let has_style = border_ir.style != "WithoutBorder";
    let has_width = border_ir.width != 0;
    if !has_style && !has_width {
        return format!("{indent}<value xsi:type=\"core:BorderDef\"/>{eol}");
    }
    let mut out = format!("{indent}<value xsi:type=\"core:BorderDef\">{eol}");
    if has_style {
        out.push_str(&format!(
            "{indent}  <style>{}</style>{eol}",
            escape_xml(&border_ir.style)
        ));
    }
    if has_width {
        out.push_str(&format!(
            "{indent}  <width>{}</width>{eol}",
            border_ir.width
        ));
    }
    out.push_str(&format!("{indent}</value>{eol}"));
    out
}

// ---------------------------------------------------------------------------
// StyleItem.Value: Brace / Designer XML / EDT <-> StyleValueIr
// ---------------------------------------------------------------------------

/// Decodes `{"#", <type_uuid>, <n>, <payload>[, 0]}` into [`StyleValueIr`].
pub fn decode_style_value_brace(
    node: &Brace,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<StyleValueIr> {
    let fields = as_list(node, label)?;
    if as_str(item(fields, 0, label)?, label)? != "#" {
        bail!("{label}: StyleItem value must start with \"#\"");
    }
    let type_uuid = as_atom(item(fields, 1, label)?, label)?;
    let payload = item(fields, 3, label)?;
    match type_uuid {
        COLOR_TYPE_UUID => Ok(StyleValueIr::Color(decode_color_brace(
            payload, resolver, label,
        )?)),
        FONT_TYPE_UUID => Ok(StyleValueIr::Font(decode_font_brace(
            payload, resolver, label,
        )?)),
        BORDER_TYPE_UUID => Ok(StyleValueIr::Border(decode_border_brace(payload, label)?)),
        other => bail!("{label}: unknown StyleItem value type `{other}`"),
    }
}

/// Encodes [`StyleValueIr`] into `{"#", <type_uuid>, ...}`.
pub fn encode_style_value_brace(
    value: &StyleValueIr,
    profile: ProfileId,
    resolver: &dyn RefResolver,
    label: &str,
) -> Result<Brace> {
    match value {
        StyleValueIr::Color(color) => Ok(brace_list![
            Brace::str("#"),
            Brace::atom(COLOR_TYPE_UUID),
            Brace::num(2),
            encode_color_brace(color, profile, resolver, label)?,
        ]),
        StyleValueIr::Font(font) => Ok(brace_list![
            Brace::str("#"),
            Brace::atom(FONT_TYPE_UUID),
            Brace::num(1),
            encode_font_brace(font, profile, resolver, label)?,
            Brace::num(0),
        ]),
        StyleValueIr::Border(border_ir) => Ok(brace_list![
            Brace::str("#"),
            Brace::atom(BORDER_TYPE_UUID),
            Brace::num(1),
            encode_border_brace(border_ir, label)?,
            Brace::num(0),
        ]),
    }
}

fn is_designer_type_attr(
    key: &str,
    node: &XmlNode,
    ancestor_namespaces: &[&[(String, String)]],
) -> bool {
    // The compact metadata DOM passes local attribute names without prefixes.
    key == "type"
        || key.strip_suffix(":type").is_some_and(|prefix| {
            node.namespace_uri(prefix, ancestor_namespaces) == standard_namespace("xsi")
        })
}

fn resolve_v8ui_xsi_type<'a>(
    xsi: &'a str,
    ancestor_namespaces: &[&[(String, String)]],
    node: &XmlNode,
) -> Option<&'a str> {
    let (prefix, local) = xsi.trim().split_once(':').unwrap_or(("", xsi.trim()));
    (node.namespace_uri(prefix, ancestor_namespaces) == standard_namespace("v8ui")).then_some(local)
}

/// Decodes Designer XML `<Value xsi:type="v8ui:Color|Font|Border">` into [`StyleValueIr`].
///
/// Honors `<Value>`'s own `xsi:type` even when `<Type>` disagrees (matching
/// native 1C serialization behavior); falls back to `declared_type` only when
/// `xsi:type` is absent.
pub fn decode_style_value_designer(
    node: &XmlNode,
    ancestor_namespaces: &[&[(String, String)]],
    profile: ProfileId,
    declared_type: Option<&str>,
    label: &str,
) -> Result<StyleValueIr> {
    let value_kind = if let Some((_, xsi)) = node
        .attrs
        .iter()
        .find(|(key, _)| is_designer_type_attr(key, node, ancestor_namespaces))
    {
        resolve_v8ui_xsi_type(xsi, ancestor_namespaces, node)
            .ok_or_else(|| anyhow!("{label}: unsupported StyleItem value type `{xsi}`"))?
    } else {
        declared_type.ok_or_else(|| anyhow!("{label}: StyleItem <Value> missing xsi:type"))?
    };
    match value_kind {
        "Color" => Ok(StyleValueIr::Color(decode_color_designer(
            &node.text, label,
        )?)),
        "Font" => Ok(StyleValueIr::Font(decode_font_designer(
            node,
            ancestor_namespaces,
            profile,
            label,
        )?)),
        "Border" => Ok(StyleValueIr::Border(decode_border_designer(node, label)?)),
        other => bail!("{label}: unsupported StyleItem value type `{other}`"),
    }
}

/// Encodes [`StyleValueIr`] into a Designer XML `<Value ...>` node.
pub fn encode_style_value_designer(
    value: &StyleValueIr,
    tag: &str,
    resolver: &dyn RefResolver,
) -> Result<XmlNode> {
    Ok(match value {
        StyleValueIr::Color(color) => XmlNode {
            local: tag.to_owned(),
            attrs: vec![("xsi:type".to_owned(), "v8ui:Color".to_owned())],
            text: encode_color_designer(color, resolver)?,
            ..Default::default()
        },
        StyleValueIr::Font(font) => encode_font_designer(font, tag, resolver)?,
        StyleValueIr::Border(border_ir) => encode_border_designer(border_ir, tag),
    })
}

/// Decodes EDT `<value xsi:type="core:ColorValue|FontValue|BorderValue">` into [`StyleValueIr`].
pub fn decode_style_value_edt(node: &XmlNode, label: &str) -> Result<StyleValueIr> {
    let outer_xsi = node
        .xsi_type_attr()
        .ok_or_else(|| anyhow!("{label}: EDT StyleItem <value> missing xsi:type"))?;
    if node.children.len() != 1 || node.children[0].local != "value" {
        bail!("{label}: EDT StyleItem <value> must contain exactly one nested <value>");
    }
    let inner = &node.children[0];
    match outer_xsi {
        "core:ColorValue" => Ok(StyleValueIr::Color(decode_color_edt(inner, label)?)),
        "core:FontValue" => Ok(StyleValueIr::Font(decode_font_edt(inner, label)?)),
        "core:BorderValue" => Ok(StyleValueIr::Border(decode_border_edt(inner, label)?)),
        other => bail!("{label}: unsupported EDT StyleItem outer xsi:type `{other}`"),
    }
}

/// Encodes [`StyleValueIr`] into EDT `<value xsi:type="core:...">...</value>`.
pub fn encode_style_value_edt(
    value: &StyleValueIr,
    tag: &str,
    indent: &str,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<String> {
    let inner_indent = format!("{indent}  ");
    let (outer_xsi, inner) = match value {
        StyleValueIr::Color(color) => (
            "core:ColorValue",
            encode_color_edt(color, "value", &inner_indent, eol, resolver)?,
        ),
        StyleValueIr::Font(font) => (
            "core:FontValue",
            encode_font_edt(font, &inner_indent, eol, resolver)?,
        ),
        StyleValueIr::Border(border_ir) => (
            "core:BorderValue",
            encode_border_edt(border_ir, &inner_indent, eol),
        ),
    };
    Ok(format!(
        "{indent}<{tag} xsi:type=\"{outer_xsi}\">{eol}{inner}{indent}</{tag}>{eol}"
    ))
}
