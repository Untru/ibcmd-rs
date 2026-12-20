//! Shared `PictureIr` codec for every wire form: CF/1CD brace, Designer XML,
//! EDT `.mdo`/`.form` fragments.
//!
//! `PictureIr` is the single canonical value model; this module is the only
//! place that translates its wire spellings and legacy record revisions.

use anyhow::{Context, Result, anyhow, bail};

use ibcmd_restructure::brace::Brace;
use ibcmd_restructure::brace_list;

use crate::ir::{PictureIr, RefResolver};
use crate::xml_codec::{XmlNode, escape_xml};

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

fn as_list<'a>(node: &'a Brace, label: &str) -> Result<&'a [Brace]> {
    node.as_list()
        .ok_or_else(|| anyhow!("{label}: expected brace list"))
}

fn as_atom<'a>(node: &'a Brace, label: &str) -> Result<&'a str> {
    node.as_atom()
        .ok_or_else(|| anyhow!("{label}: expected atom"))
}

fn as_str<'a>(node: &'a Brace, label: &str) -> Result<&'a str> {
    node.as_str()
        .ok_or_else(|| anyhow!("{label}: expected quoted string"))
}

fn as_i64(node: &Brace, label: &str) -> Result<i64> {
    as_atom(node, label)?
        .parse::<i64>()
        .map_err(|_| anyhow!("{label}: expected integer"))
}

/// Decodes one stored brace picture record into canonical [`PictureIr`].
pub fn decode_brace(node: &Brace, resolver: &dyn RefResolver, label: &str) -> Result<PictureIr> {
    let items = as_list(node, label)?;
    let tag = as_atom(&items[0], label)?;
    if !ibcmd_format_schema::picture::supports(tag, items.len()) {
        bail!("{label}: unsupported picture record revision {tag}");
    }
    if !matches!(items.get(3), Some(Brace::Str(_))) {
        bail!("{label}: picture slot 3 must be a string");
    }
    let present = as_i64(&items[1], label)?;
    if present == 0 {
        return Ok(PictureIr::Empty);
    }
    if present != 1 {
        bail!("{label}: picture present flag must be 0 or 1, got {present}");
    }
    // Legacy generic records stored the reference text in slot 3; command
    // records store the source list in slot 2 and leave slot 3 empty.
    let legacy_reference = as_str(&items[3], label)?.to_owned();
    let reference = if !legacy_reference.is_empty() {
        legacy_reference
    } else {
        let reference = as_list(&items[2], label)?;
        match reference {
            [code] => {
                let code = as_i64(code, label)?;
                if code == 0 {
                    "0".to_owned()
                } else {
                    let name = ibcmd_format_schema::pictures::picture_name(code)
                        .ok_or_else(|| anyhow!("{label}: unknown picture code {code}"))?;
                    format!("StdPicture.{name}")
                }
            }
            [zero, uuid] if as_atom(zero, label)? == "0" => {
                let uuid = as_atom(uuid, label)?.to_ascii_lowercase();
                if !is_uuid(&uuid) {
                    bail!("{label}: bad picture uuid {uuid:?}");
                }
                if let Some(name) = ibcmd_format_schema::pictures::standard_picture_name(&uuid) {
                    name.to_owned()
                } else if let Some(name) = resolver.picture_name_of(&uuid) {
                    name.to_owned()
                } else {
                    format!("0:{uuid}")
                }
            }
            _ => bail!("{label}: unsupported picture reference"),
        }
    };
    let load_transparent = as_i64(&items[6], label)? != 0;
    let x = as_i64(&items[4], label)?;
    let y = as_i64(&items[5], label)?;
    Ok(PictureIr::Ref {
        reference,
        load_transparent,
        pixel: (x != -1 || y != -1).then_some((x, y)),
    })
}

/// Encodes canonical [`PictureIr`] into the current brace revision `4`.
pub fn encode_brace(picture: &PictureIr, resolver: &dyn RefResolver, label: &str) -> Result<Brace> {
    match picture {
        PictureIr::Empty => Ok(brace_list![
            Brace::num(4),
            Brace::num(0),
            brace_list![Brace::num(0)],
            Brace::str(""),
            Brace::num(-1),
            Brace::num(-1),
            Brace::flag(true),
            Brace::num(0),
            Brace::str(""),
        ]),
        PictureIr::Ref {
            reference,
            load_transparent,
            pixel,
        } => {
            let source = if reference == "0" {
                Some(brace_list![Brace::num(0)])
            } else if let Some(code) = ibcmd_format_schema::pictures::picture_code(reference) {
                Some(brace_list![Brace::num(code)])
            } else if let Some(uuid) =
                ibcmd_format_schema::pictures::standard_picture_uuid(reference)
            {
                Some(brace_list![Brace::num(0), Brace::uuid(uuid)])
            } else if let Some(uuid) = resolver.uuid_of(reference) {
                Some(brace_list![Brace::num(0), Brace::uuid(uuid)])
            } else if let Some(rest) = reference.strip_prefix("0:") {
                if !is_uuid(rest) {
                    bail!("{label}: bad explicit picture uuid {rest:?}");
                }
                Some(brace_list![
                    Brace::num(0),
                    Brace::uuid(&rest.to_ascii_lowercase())
                ])
            } else {
                None
            };
            let (x, y) = pixel.unwrap_or((-1, -1));
            if let Some(source) = source {
                Ok(brace_list![
                    Brace::num(4),
                    Brace::num(1),
                    source,
                    Brace::str(""),
                    Brace::num(x),
                    Brace::num(y),
                    Brace::flag(*load_transparent),
                    Brace::num(0),
                    Brace::str(""),
                ])
            } else if reference.starts_with("CommonPicture.") {
                Ok(brace_list![
                    Brace::num(4),
                    Brace::num(1),
                    brace_list![Brace::num(0)],
                    Brace::str(reference),
                    Brace::num(x),
                    Brace::num(y),
                    Brace::flag(*load_transparent),
                    Brace::num(0),
                    Brace::str(""),
                ])
            } else {
                bail!("{label}: unsupported picture reference `{reference}`")
            }
        }
    }
}

fn parse_bool(text: &str, label: &str) -> Result<bool> {
    match text.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => bail!("{label}: expected true/false, got {other:?}"),
    }
}

pub fn xml_leaf(prefix: &'static str, local: &'static str, text: impl Into<String>) -> XmlNode {
    XmlNode {
        local: local.to_owned(),
        prefix: prefix.to_owned(),
        text: text.into(),
        ..XmlNode::default()
    }
}

/// Decodes a Designer XML `<Picture>` element node into canonical [`PictureIr`].
pub fn decode_designer_xml(node: &XmlNode) -> Result<PictureIr> {
    if node.child("Abs").is_some() {
        bail!("an inline <Picture><Abs> is not supported");
    }
    let Some(reference_node) = node.child("Ref") else {
        return Ok(PictureIr::Empty);
    };
    let reference = reference_node.text.trim();
    if reference.is_empty() {
        return Ok(PictureIr::Empty);
    }
    let load_transparent = match node.child("LoadTransparent") {
        Some(value) => parse_bool(&value.text, "<LoadTransparent>")?,
        None => false,
    };
    let pixel = match node.child("TransparentPixel") {
        Some(pixel) => {
            let coordinate = |name: &str| -> Result<i64> {
                pixel
                    .attr(name)
                    .unwrap_or("-1")
                    .trim()
                    .parse::<i64>()
                    .with_context(|| format!("bad picture coordinate <{name}>"))
            };
            Some((coordinate("x")?, coordinate("y")?))
        }
        None => None,
    };
    Ok(PictureIr::Ref {
        reference: reference.to_owned(),
        load_transparent,
        pixel,
    })
}

/// Encodes canonical [`PictureIr`] into a Designer XML `<Picture>` node.
pub fn encode_designer_xml(picture: &PictureIr) -> XmlNode {
    let mut node = XmlNode {
        local: "Picture".to_owned(),
        ..XmlNode::default()
    };
    if let PictureIr::Ref {
        reference,
        load_transparent,
        pixel,
    } = picture
    {
        node.children.push(xml_leaf("xr", "Ref", reference.clone()));
        node.children.push(xml_leaf(
            "xr",
            "LoadTransparent",
            if *load_transparent { "true" } else { "false" },
        ));
        if let Some((x, y)) = pixel {
            let mut transparent = XmlNode {
                local: "TransparentPixel".to_owned(),
                prefix: "xr".to_owned(),
                ..XmlNode::default()
            };
            transparent.attrs.push(("x".to_owned(), x.to_string()));
            transparent.attrs.push(("y".to_owned(), y.to_string()));
            node.children.push(transparent);
        }
    }
    node
}

/// Decodes one EDT picture property element `<picture>...</picture>`.
pub fn decode_edt_node(node: &XmlNode) -> Result<PictureIr> {
    let reference = node
        .child("picture")
        .ok_or_else(|| anyhow!("EDT <picture> missing <picture> child"))?
        .text
        .trim()
        .to_owned();
    let load_transparent = reference.starts_with("StdPicture.");
    let pixel = node.child("transparentPixel").map(|pixel| {
        (
            pixel
                .attr("x")
                .unwrap_or("-1")
                .trim()
                .parse::<i64>()
                .unwrap_or(-1),
            pixel
                .attr("y")
                .unwrap_or("-1")
                .trim()
                .parse::<i64>()
                .unwrap_or(-1),
        )
    });
    Ok(PictureIr::Ref {
        reference,
        load_transparent,
        pixel,
    })
}

/// Renders one EDT picture property element, or the empty string for an empty
/// picture (which the caller omits).
pub fn encode_edt_field(picture: &PictureIr, tag: &str, eol: &str) -> Result<String> {
    let PictureIr::Ref {
        reference,
        load_transparent,
        pixel,
    } = picture
    else {
        return Ok(String::new());
    };
    let derived = reference.starts_with("StdPicture.");
    if *load_transparent != derived {
        bail!(
            "picture `{reference}` has LoadTransparent={load_transparent}, which EDT cannot represent (expected {derived})"
        );
    }
    let mut out = format!(
        "  <{} xsi:type=\"core:PictureRef\">{eol}    <picture>{}</picture>{eol}",
        tag,
        escape_xml(reference)
    );
    if let Some((x, y)) = pixel {
        out.push_str(&format!("    <transparentPixel x=\"{x}\" y=\"{y}\"/>{eol}"));
    }
    out.push_str(&format!("  </{}>{eol}", tag));
    Ok(out)
}
