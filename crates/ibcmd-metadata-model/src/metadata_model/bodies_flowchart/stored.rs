//! Validate complete stored graphical templates before activation.
//! The template path shares the writer's value domains but retains raw bytes.
//! A business-process item needs its own validated routing and service rows.

use anyhow::{Context, Result, ensure};
use ibcmd_compiler_families::compiler::families::native::{NativeValue, parse_graphical_template};
use ibcmd_schema::graphical_scheme as l;
use std::collections::BTreeSet;

/// Maximum stored layout for the selected platform. An older configuration
/// can retain its legacy colours and fonts when opened on a newer platform.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GraphicalLayout {
    Legacy,
    Through85,
}

impl GraphicalLayout {
    pub fn for_target(context: &super::super::export::ExportContext) -> Self {
        if context.platform().form_layout() >= ibcmd_platform::FormLayout::V8_5_1 {
            Self::Through85
        } else {
            Self::Legacy
        }
    }
}

fn member(value: &NativeValue, domain: &[(&str, i64)]) -> Result<()> {
    let code = num(value)?;
    ensure!(
        domain.iter().any(|&(_, v)| v == code),
        "unknown graphical property value {code}"
    );
    Ok(())
}

fn list(value: &NativeValue) -> Result<&[NativeValue]> {
    value
        .as_list()
        .context("graphical schema field is not a list")
}

fn atom(value: &NativeValue) -> Result<&str> {
    value
        .as_token()
        .context("graphical schema field is not an atom")
}

fn num(value: &NativeValue) -> Result<i64> {
    let raw = atom(value)?;
    let number = raw
        .parse::<i64>()
        .context("invalid graphical schema integer")?;
    ensure!(
        raw == number.to_string(),
        "noncanonical graphical schema integer"
    );
    Ok(number)
}

fn count(value: &NativeValue) -> Result<usize> {
    usize::try_from(num(value)?).context("invalid graphical schema count")
}

fn flag(value: &NativeValue) -> Result<()> {
    let value = num(value)?;
    ensure!(value == 0 || value == 1, "invalid graphical schema flag");
    Ok(())
}

fn text(value: &NativeValue) -> Result<&str> {
    let value = value
        .as_text()
        .context("graphical schema property is not text")?;
    let valid = value.chars().all(|c| matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}'));
    ensure!(
        valid,
        "graphical text contains a character forbidden in XML 1.0"
    );
    Ok(value)
}

fn counted(values: &[NativeValue]) -> Result<&[NativeValue]> {
    let (head, rest) = values
        .split_first()
        .context("missing graphical schema count")?;
    ensure!(
        count(head)? == rest.len(),
        "graphical schema sequence count differs"
    );
    Ok(rest)
}

fn localized(value: &NativeValue) -> Result<()> {
    let [tag, rest @ ..] = list(value)? else {
        anyhow::bail!("missing graphical schema localized record")
    };
    ensure!(
        num(tag)? == 1,
        "invalid graphical schema localized record version"
    );
    let mut seen = BTreeSet::new();
    for pair in counted(rest)? {
        let [language, value] = list(pair)? else {
            anyhow::bail!("invalid graphical schema localized pair")
        };
        ensure!(
            !text(language)?.is_empty() && seen.insert(text(language)?),
            "invalid graphical schema localized language"
        );
        text(value)?;
    }
    Ok(())
}

fn color(value: &NativeValue) -> Result<bool> {
    let [version, kind, payload, rest @ ..] = list(value)? else {
        anyhow::bail!("invalid graphical schema color envelope")
    };
    let kind = num(kind)?;
    let modern = match num(version)? {
        l::COLOR_LEGACY_VERSION if rest.is_empty() => false,
        l::COLOR_MODERN_VERSION if matches!(rest,[tag] if num(tag).ok()==Some(kind)) => true,
        _ => anyhow::bail!("unmeasured graphical schema color revision"),
    };
    let [code] = list(payload)? else {
        anyhow::bail!("invalid graphical schema stock color")
    };
    let code = num(code)?;
    ensure!(
        (kind == l::AUTO_COLOR && code == 0)
            || (kind == l::PLATFORM_COLOR && l::MEASURED_STYLE_COLORS.contains(&code)),
        "unmeasured graphical schema color"
    );
    Ok(modern)
}

fn style(value: &NativeValue, modern: bool, geometry_transparent: &NativeValue) -> Result<()> {
    let fields = list(value)?;
    let [
        version,
        back,
        line,
        foreground,
        font,
        tooltip,
        horizontal,
        vertical,
        location,
        z,
        hyperlink,
        transparent,
        first,
        tail @ ..,
    ] = fields
    else {
        anyhow::bail!("invalid graphical style record")
    };
    let version = num(version)?;
    match (version, tail) {
        (l::STYLE_LEGACY_VERSION, []) => {}
        (l::STYLE_VERSION, [second]) => {
            ensure!(
                num(second)? == l::STYLE_RESERVED_VALUE,
                "unknown graphical style trailer"
            );
        }
        _ => anyhow::bail!(
            "unsupported graphical style revision {version} with {} fields",
            fields.len()
        ),
    }
    for item in [back, line, foreground] {
        ensure!(
            color(item)? == modern,
            "mixed graphical schema color revisions"
        );
    }
    let [version, tail @ ..] = list(font)? else {
        anyhow::bail!("invalid graphical schema font")
    };
    ensure!(
        num(version)?
            == (if modern {
                l::AUTO_FONT_MODERN_VERSION
            } else {
                l::AUTO_FONT_LEGACY_VERSION
            })
            && tail.len() == l::AUTO_FONT_FIELDS.len()
            && tail
                .iter()
                .zip(l::AUTO_FONT_FIELDS)
                .all(|(node, v)| num(node).ok() == Some(*v)),
        "unmeasured graphical schema font"
    );
    localized(tooltip)?;
    member(horizontal, super::HORIZONTAL_ALIGNS)?;
    member(vertical, super::VERTICAL_ALIGNS)?;
    member(location, super::PICTURE_LOCATIONS)?;
    num(z)?;
    flag(hyperlink)?;
    flag(transparent)?;
    ensure!(
        num(transparent)? == num(geometry_transparent)?,
        "graphical transparency flags disagree"
    );
    ensure!(num(first)? == 0, "unknown graphical style trailer");
    Ok(())
}

fn picture(value: &NativeValue) -> Result<()> {
    let fields = list(value)?;
    let [version, kind, mask, name, x, y, data_flag, tail @ ..] = fields else {
        anyhow::bail!("invalid graphical schema picture envelope")
    };
    let [mask] = list(mask)? else {
        anyhow::bail!("invalid graphical schema picture mask")
    };
    let version = num(version)?;
    ensure!(
        num(mask)? == 0 && text(name)?.is_empty() && num(x)? == -1 && num(y)? == -1,
        "unmeasured graphical schema picture record"
    );
    let empty_tail = |tail: &[NativeValue]| -> bool {
        let [zero, value] = tail else {
            return false;
        };
        num(zero).ok() == Some(0) && value.as_text().is_some_and(str::is_empty)
    };
    match num(kind)? {
        l::EMPTY_PICTURE_KIND => match version {
            l::PICTURE_LEGACY_VERSION => {
                let [zero] = tail else {
                    anyhow::bail!(
                        "invalid legacy empty graphical schema picture (version {version}, {} fields)",
                        fields.len()
                    )
                };
                ensure!(
                    num(data_flag)? == 1 && num(zero)? == 0,
                    "invalid legacy empty graphical schema picture"
                );
            }
            l::PICTURE_RECORD_VERSION => ensure!(
                num(data_flag)? == 1 && empty_tail(tail),
                "invalid empty graphical schema picture"
            ),
            _ => anyhow::bail!(
                "unsupported empty graphical schema picture version {version} with {} fields",
                fields.len()
            ),
        },
        l::INLINE_PICTURE_KIND => {
            ensure!(
                version == l::PICTURE_RECORD_VERSION,
                "unsupported inline graphical schema picture version {version}"
            );
            let [body, rest @ ..] = tail else {
                anyhow::bail!("missing inline graphical schema picture")
            };
            ensure!(
                num(data_flag)? == 0 && empty_tail(rest),
                "invalid inline graphical schema picture envelope"
            );
            let [nested] = list(body)? else {
                anyhow::bail!("invalid inline picture wrapper")
            };
            let [data] = list(nested)? else {
                anyhow::bail!("invalid inline picture payload")
            };
            let encoded = atom(data)?
                .strip_prefix(ibcmd_schema::common_resource::Base64Payload::PREFIX)
                .context("invalid inline picture encoding")?;
            let bytes = ibcmd_1c_text::decode_base64_mime(encoded)
                .context("invalid graphical schema inline picture base64")?;
            ensure!(
                encoded
                    .bytes()
                    .filter(|c| !c.is_ascii_whitespace())
                    .eq(ibcmd_1c_text::encode_base64(&bytes).bytes()),
                "noncanonical picture base64"
            );
            super::picture::validate(&bytes)?;
        }
        kind => anyhow::bail!("unmeasured graphical schema picture kind {kind}"),
    }
    Ok(())
}

fn scheme(value: &NativeValue) -> Result<bool> {
    let [body] = list(value)? else {
        anyhow::bail!("invalid graphical schema wrapper")
    };
    let [version, back, grid, hstep, vstep, mode, n, tail @ ..] = list(body)? else {
        anyhow::bail!("invalid graphical schema")
    };
    ensure!(
        atom(version)? == l::SCHEME_MARKER,
        "unknown graphical schema version"
    );
    let modern = color(back)?;
    flag(grid)?;
    count(hstep)?;
    count(vstep)?;
    member(mode, super::DRAW_GRID_MODES)?;
    ensure!(
        count(n)?.checked_mul(l::PRINT_PAIR_FIELDS) == Some(tail.len()),
        "graphical schema print parameter count differs"
    );
    let mut keys = BTreeSet::new();
    for [id, parameter] in tail.as_chunks::<{ l::PRINT_PAIR_FIELDS }>().0 {
        let key = num(id)?;
        ensure!(
            keys.insert(key) && l::PRINT_PARAMETER_IDS.contains(&key),
            "duplicate or unmeasured graphical schema print parameter key {key}"
        );
        let [tag, value] = list(parameter)? else {
            anyhow::bail!("invalid graphical schema print parameter")
        };
        ensure!(
            text(tag)? == l::PRINT_VALUE_TYPE,
            "unknown graphical schema print parameter type"
        );
        match key {
            l::PRINT_MONOCHROME => flag(value)?,
            l::PRINT_ORIENTATION => {
                let code = num(value)?;
                ensure!(
                    l::page_orientation_name(code).is_some(),
                    "unsupported graphical schema print parameter key {key} value {code}"
                );
            }
            l::PRINT_FIT => member(value, super::FIT_PAGE_MODES)?,
            _ => {
                num(value)?;
            }
        }
    }
    ensure!(
        l::PRINT_REQUIRED.iter().all(|id| keys.contains(id)),
        "missing required graphical print parameter"
    );
    Ok(modern)
}

fn item_base(value: &NativeValue) -> Result<(usize, &str)> {
    let [version, id, title, name, order] = list(value)? else {
        anyhow::bail!("invalid graphical item header")
    };
    ensure!(
        num(version)? == l::ITEM_BASE_VERSION,
        "unexpected graphical item revision"
    );
    localized(title)?;
    count(order)?;
    let name = text(name)?;
    ensure!(
        ibcmd_1c_text::is_source_path_segment(name),
        "invalid graphical item name"
    );
    Ok((count(id)?, name))
}

/// Check every drawing and its picture before retaining the original stored body.
pub fn validate_graphical_template(plain: &[u8], layout: GraphicalLayout) -> Result<()> {
    let row = parse_graphical_template(plain)?;
    let [version, graph, n, items @ ..] = list(&row)? else {
        anyhow::bail!("invalid graphical template root")
    };
    ensure!(
        atom(version)? == l::BODY_MARKER,
        "unknown graphical template root version"
    );
    let modern = scheme(graph)?;
    ensure!(
        !modern || layout == GraphicalLayout::Through85,
        "graphical schema layout is newer than the selected platform"
    );
    let n = count(n)?;
    let (trailer, items) = items
        .split_last()
        .context("missing graphical template trailing counter")?;
    ensure!(
        n.checked_mul(l::ITEM_FIELDS) == Some(items.len()) && count(trailer)? >= n,
        "graphical template counts differ"
    );
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    for [kind, item] in items.as_chunks::<{ l::ITEM_FIELDS }>().0 {
        ensure!(
            num(kind)? == l::DECORATION,
            "unmeasured graphical template item kind"
        );
        let [base, revision, wrapper] = list(item)? else {
            anyhow::bail!("invalid decoration record")
        };
        ensure!(
            num(revision)? == l::DECORATION_VERSION,
            "unknown graphical decoration version"
        );
        let (id, name) = item_base(base)?;
        ensure!(
            names.insert(name.to_lowercase()),
            "duplicate graphical item name"
        );
        ensure!(ids.insert(id), "duplicate graphical template item number");
        let [decoration] = list(wrapper)? else {
            anyhow::bail!("invalid decoration wrapper")
        };
        let [
            visual,
            revision,
            left,
            top,
            right,
            bottom,
            size,
            image,
            transparent,
            shape,
            zero_a,
            zero_b,
        ] = list(decoration)?
        else {
            anyhow::bail!("invalid decoration geometry")
        };
        style(visual, modern, transparent)?;
        ensure!(
            num(revision)? == l::DECORATION_GEOMETRY_VERSION,
            "unknown graphical decoration geometry revision"
        );
        for coordinate in [left, top, right, bottom] {
            num(coordinate)?;
        }
        member(size, super::PICTURE_SIZES)?;
        picture(image)?;
        member(shape, super::SHAPES)?;
        ensure!(
            num(zero_a)? == 0 && num(zero_b)? == 0,
            "unknown graphical decoration shape or opaque tail"
        );
    }
    Ok(())
}
