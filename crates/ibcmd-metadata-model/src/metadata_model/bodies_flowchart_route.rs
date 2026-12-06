//! Service-relevant facts of the measured stored business-process flowchart.
//! The original graph body is retained, never serialized by this reader.
use super::super::brace::{Brace, parse_row_strict};
use anyhow::{Context, Result, ensure};
use ibcmd_schema::business_task as l;
use std::collections::BTreeSet;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoutePoint {
    pub uuid: Uuid,
    pub order: u64,
}
pub struct ProcessFlowchart {
    pub points: Vec<RoutePoint>,
    pub addressing: BTreeSet<Uuid>,
}
fn list(value: &Brace) -> Result<&[Brace]> {
    value.as_list().context("flowchart field is not a list")
}
fn atom(value: &Brace) -> Result<&str> {
    value.as_atom().context("flowchart field is not an atom")
}
fn num(value: &Brace) -> Result<i64> {
    let raw = atom(value)?;
    let number = raw.parse::<i64>().context("invalid flowchart integer")?;
    ensure!(raw == number.to_string(), "noncanonical flowchart integer");
    Ok(number)
}
fn count(value: &Brace) -> Result<usize> {
    usize::try_from(num(value)?).context("invalid flowchart count")
}
fn flag(value: &Brace) -> Result<()> {
    let value = num(value)?;
    ensure!(value == 0 || value == 1, "invalid flowchart flag");
    Ok(())
}
fn text(value: &Brace) -> Result<&str> {
    value.as_str().context("flowchart property is not text")
}
fn identity(value: &Brace) -> Result<Uuid> {
    let id = atom(value)?;
    let parsed = Uuid::parse_str(id)?;
    ensure!(
        !parsed.is_nil() && parsed.to_string() == id,
        "invalid flowchart point or member identity"
    );
    Ok(parsed)
}
fn has_version(value: &Brace, version: i64, fields: usize) -> Result<&[Brace]> {
    let fields_list = list(value)?;
    ensure!(
        fields_list.len() == fields && fields_list.first() == Some(&Brace::num(version)),
        "invalid flowchart record framing"
    );
    Ok(fields_list)
}
fn counted(values: &[Brace]) -> Result<&[Brace]> {
    let (head, rest) = values.split_first().context("missing flowchart count")?;
    ensure!(
        count(head)? == rest.len(),
        "flowchart sequence count differs"
    );
    Ok(rest)
}
fn localized(value: &Brace) -> Result<()> {
    let [tag, rest @ ..] = list(value)? else {
        anyhow::bail!("missing flowchart localized record")
    };
    ensure!(num(tag)? == 1, "invalid flowchart localized record version");
    let mut seen = BTreeSet::new();
    for pair in counted(rest)? {
        let [language, value] = list(pair)? else {
            anyhow::bail!("invalid flowchart localized pair")
        };
        ensure!(
            !text(language)?.is_empty() && seen.insert(text(language)?),
            "invalid flowchart localized language"
        );
        text(value)?;
    }
    Ok(())
}
fn color(value: &Brace) -> Result<bool> {
    let [version, kind, payload, rest @ ..] = list(value)? else {
        anyhow::bail!("invalid flowchart color envelope")
    };
    let kind = num(kind)?;
    let modern = match num(version)? {
        l::COLOR_LEGACY_VERSION if rest.is_empty() => false,
        l::COLOR_MODERN_VERSION if matches!(rest,[tag] if num(tag).ok()==Some(kind)) => true,
        _ => anyhow::bail!("unmeasured flowchart color revision"),
    };
    let [code] = list(payload)? else {
        anyhow::bail!("invalid flowchart stock color")
    };
    let code = num(code)?;
    ensure!(
        (kind == l::AUTO_COLOR && code == 0)
            || (kind == l::PLATFORM_COLOR && l::MEASURED_STYLE_COLORS.contains(&code)),
        "unmeasured flowchart color"
    );
    Ok(modern)
}
fn style(value: &Brace, modern: bool) -> Result<()> {
    let [_, back, line, foreground, font, tooltip, remaining @ ..] =
        has_version(value, l::STYLE_VERSION, 14)?
    else {
        unreachable!()
    };
    for item in [back, line, foreground] {
        ensure!(color(item)? == modern, "mixed flowchart color revisions");
    }
    let [version, tail @ ..] = list(font)? else {
        anyhow::bail!("invalid flowchart font")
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
        "unmeasured flowchart font"
    );
    localized(tooltip)?;
    for item in remaining {
        num(item)?;
    }
    Ok(())
}
fn line(value: &Brace) -> Result<()> {
    let [_, reserved, mask, width, style, gap, identity, tail] =
        has_version(value, l::LINE_RECORD_VERSION, 8)?
    else {
        unreachable!()
    };
    ensure!(
        num(reserved)? == 0
            && list(mask)? == [Brace::num(0)]
            && (0..=3).contains(&num(style)?)
            && num(width)? > 0
            && atom(identity)? == super::LINE_RECORD_UUID
            && num(tail)? == 0,
        "unmeasured flowchart line record"
    );
    flag(gap)?;
    Ok(())
}
fn picture(value: &Brace) -> Result<()> {
    let [version, kind, mask, name, x, y, data_flag, tail @ ..] = list(value)? else {
        anyhow::bail!("invalid flowchart picture envelope")
    };
    ensure!(
        num(version)? == l::PICTURE_RECORD_VERSION
            && list(mask)? == [Brace::num(0)]
            && text(name)?.is_empty()
            && num(x)? == -1
            && num(y)? == -1,
        "unmeasured flowchart picture record"
    );
    let empty_tail = |tail: &[Brace]| -> bool {
        let [zero, value] = tail else {
            return false;
        };
        zero == &Brace::num(0) && value.as_str().is_some_and(str::is_empty)
    };
    match num(kind)? {
        l::EMPTY_PICTURE_KIND => ensure!(
            num(data_flag)? == 1 && empty_tail(tail),
            "invalid empty flowchart picture"
        ),
        l::INLINE_PICTURE_KIND => {
            let [body, rest @ ..] = tail else {
                anyhow::bail!("missing inline flowchart picture")
            };
            ensure!(
                num(data_flag)? == 0 && empty_tail(rest),
                "invalid inline flowchart picture envelope"
            );
            let [nested] = list(body)? else {
                anyhow::bail!("invalid inline picture wrapper")
            };
            let [data] = list(nested)? else {
                anyhow::bail!("invalid inline picture payload")
            };
            let encoded = atom(data)?
                .strip_prefix(l::BASE64_MARKER)
                .context("invalid inline picture encoding")?;
            let bytes = ibcmd_1c_text::decode_base64_mime_lenient(encoded)
                .context("invalid flowchart inline picture base64")?;
            const GIF_SIGNATURES: [&[u8]; 2] = [b"GIF87a", b"GIF89a"];
            const GIF_TRAILER: u8 = 0x3b;
            let gif = bytes.len() >= 14
                && GIF_SIGNATURES
                    .iter()
                    .any(|signature| bytes.starts_with(signature))
                && bytes.last() == Some(&GIF_TRAILER)
                && bytes[6..8] != [0, 0]
                && bytes[8..10] != [0, 0];
            ensure!(
                gif || png_container(&bytes),
                "unmeasured inline flowchart picture kind"
            );
        }
        _ => anyhow::bail!("unmeasured flowchart picture kind"),
    }
    Ok(())
}

// A graphical template's inline PNG uses the same storage envelope as a GIF.
// Check the complete PNG chunk framing and checksums without decoding pixels
// or imposing a synthetic size limit on a preserved asset.
fn png_container(bytes: &[u8]) -> bool {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    const HEADER_CHUNK: &[u8] = b"IHDR";
    const DATA_CHUNK: &[u8] = b"IDAT";
    const END_CHUNK: &[u8] = b"IEND";
    let Some(mut rest) = bytes.strip_prefix(SIGNATURE) else {
        return false;
    };
    let mut first = true;
    let mut data = false;
    while !rest.is_empty() {
        let Some((length, next)) = rest.split_at_checked(4) else {
            return false;
        };
        let length = u32::from_be_bytes(length.try_into().expect("four bytes")) as usize;
        let Some(chunk_size) = length.checked_add(4) else {
            return false;
        };
        let Some((chunk, next)) = next.split_at_checked(chunk_size) else {
            return false;
        };
        let Some((checksum, next)) = next.split_at_checked(4) else {
            return false;
        };
        let (kind, payload) = chunk.split_at(4);
        if !kind.iter().all(u8::is_ascii_alphabetic) {
            return false;
        }
        let mut crc = !0u32;
        for byte in chunk {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = (crc >> 1) ^ (0xedb88320 & 0u32.wrapping_sub(crc & 1));
            }
        }
        if !crc != u32::from_be_bytes(checksum.try_into().expect("four bytes")) {
            return false;
        }
        if first {
            if kind != HEADER_CHUNK
                || payload.len() != 13
                || payload[..4] == [0; 4]
                || payload[4..8] == [0; 4]
            {
                return false;
            }
            let valid_depth = match payload[9] {
                0 => matches!(payload[8], 1 | 2 | 4 | 8 | 16),
                2 | 4 | 6 => matches!(payload[8], 8 | 16),
                3 => matches!(payload[8], 1 | 2 | 4 | 8),
                _ => false,
            };
            if !valid_depth || payload[10] != 0 || payload[11] != 0 || payload[12] > 1 {
                return false;
            }
            first = false;
        } else if kind == HEADER_CHUNK {
            return false;
        }
        if kind == DATA_CHUNK {
            data = true;
        }
        if kind == END_CHUNK {
            return payload.is_empty() && data && next.is_empty();
        }
        rest = next;
    }
    false
}
fn geometry(value: &Brace, modern: bool) -> Result<()> {
    let fields = list(value)?;
    let [
        visual,
        version,
        top,
        left,
        bottom,
        right,
        port_count,
        tail @ ..,
    ] = fields
    else {
        anyhow::bail!("invalid flowchart shape geometry")
    };
    style(visual, modern)?;
    ensure!(
        num(version)? == l::SHAPE_GEOMETRY_VERSION,
        "unknown flowchart shape geometry version"
    );
    for item in [top, left, bottom, right] {
        num(item)?;
    }
    let ports = count(port_count)?
        .checked_mul(2)
        .context("flowchart port count overflow")?;
    ensure!(
        ports.checked_add(3) == Some(tail.len()),
        "flowchart geometry port count differs"
    );
    for port in &tail[..ports] {
        num(port)?;
    }
    let [picture_size, picture, border] = &tail[ports..] else {
        unreachable!()
    };
    num(picture_size)?;
    self::picture(picture)?;
    line(border)?;
    Ok(())
}
fn line_geometry(value: &Brace, modern: bool) -> Result<()> {
    let [wrapped] = list(value)? else {
        anyhow::bail!("invalid flowchart connection geometry wrapper")
    };
    let [visual, version, points, rest @ ..] = list(wrapped)? else {
        anyhow::bail!("invalid flowchart connection geometry")
    };
    style(visual, modern)?;
    ensure!(
        num(version)? == l::LINE_GEOMETRY_VERSION,
        "unknown flowchart line geometry version"
    );
    let positions = count(points)?
        .checked_mul(2)
        .context("flowchart pivot count overflow")?;
    let (pivot, rest) = rest
        .split_at_checked(positions)
        .context("flowchart pivot count differs")?;
    for item in pivot {
        num(item)?;
    }
    let [border, location, from, to, segment_count, segments @ ..] = rest else {
        anyhow::bail!("missing flowchart line geometry fields")
    };
    line(border)?;
    for item in [location, from, to] {
        num(item)?;
    }
    let expected = count(segment_count)?
        .checked_mul(5)
        .and_then(|n| n.checked_add(2))
        .context("flowchart segment count overflow")?;
    ensure!(
        segments.len() == expected,
        "flowchart segment count differs"
    );
    for item in segments {
        num(item)?;
    }
    Ok(())
}
fn events(value: &Brace, maximum: usize) -> Result<()> {
    let mut seen = BTreeSet::new();
    for item in counted(list(value)?)? {
        let [index, handler] = list(item)? else {
            anyhow::bail!("invalid flowchart event")
        };
        let index = count(index)?;
        ensure!(
            index < maximum && seen.insert(index) && !text(handler)?.is_empty(),
            "unmeasured flowchart event slot"
        );
    }
    Ok(())
}
fn scheme(value: &Brace) -> Result<bool> {
    let [body] = list(value)? else {
        anyhow::bail!("invalid flowchart scheme wrapper")
    };
    let [version, back, grid, hstep, vstep, mode, n, tail @ ..] = list(body)? else {
        anyhow::bail!("invalid flowchart scheme")
    };
    ensure!(
        num(version)? == l::FLOWCHART_SCHEME_VERSION,
        "unknown flowchart scheme version"
    );
    let modern = color(back)?;
    flag(grid)?;
    for item in [hstep, vstep, mode] {
        num(item)?;
    }
    ensure!(
        count(n)?.checked_mul(2) == Some(tail.len()),
        "flowchart print parameter count differs"
    );
    let mut keys = BTreeSet::new();
    for pair in tail.chunks_exact(2) {
        let key = num(&pair[0])?;
        ensure!(
            keys.insert(key) && l::PRINT_PARAMETER_IDS.contains(&key),
            "duplicate or unmeasured flowchart print parameter"
        );
        let [tag, value] = list(&pair[1])? else {
            anyhow::bail!("invalid flowchart print parameter")
        };
        ensure!(
            text(tag)? == l::PRINT_VALUE_TYPE,
            "unknown flowchart print parameter type"
        );
        num(value)?;
    }
    Ok(modern)
}
fn base_fields(value: &Brace) -> Result<(i64, u64)> {
    let [_, id, title, name, order] = has_version(value, l::ITEM_BASE_VERSION, 5)? else {
        unreachable!()
    };
    let id = num(id)?;
    ensure!(id > 0, "invalid flowchart item number");
    localized(title)?;
    ensure!(!text(name)?.is_empty(), "empty flowchart item name");
    let order = u64::try_from(num(order)?).context("negative flowchart item order")?;
    Ok((id, order))
}

fn base(value: &Brace) -> Result<(i64, u64)> {
    let (id, order) = base_fields(value)?;
    ensure!(
        order <= l::MAX_ROUTE_ORDER,
        "flowchart order exceeds route field"
    );
    Ok((id, order))
}

/// Verify the graphical-template storage grammar independently of application
/// route-point materialization. Decorations have no route table or service
/// consequence. Retain the original stored body after checking every field.
pub fn validate_graphical_template(plain: &[u8]) -> Result<()> {
    let row = parse_row_strict(plain)?;
    let [version, graph, n, items @ ..] = list(&row)? else {
        anyhow::bail!("invalid graphical template root")
    };
    ensure!(
        num(version)? == l::FLOWCHART_VERSION,
        "unknown graphical template root version"
    );
    let modern = scheme(graph)?;
    let n = count(n)?;
    let (trailer, items) = items
        .split_last()
        .context("missing graphical template trailing counter")?;
    ensure!(
        n.checked_mul(2) == Some(items.len()) && count(trailer)? >= n,
        "graphical template counts differ"
    );
    let mut ids = BTreeSet::new();
    for pair in items.chunks_exact(2) {
        ensure!(
            num(&pair[0])? == l::DECORATION,
            "unmeasured graphical template item kind"
        );
        let [base, revision, wrapper] = list(&pair[1])? else {
            anyhow::bail!("invalid decoration record")
        };
        ensure!(
            num(revision)? == l::DECORATION_VERSION,
            "unknown graphical decoration version"
        );
        let (id, _) = base_fields(base)?;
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
        style(visual, modern)?;
        ensure!(
            num(revision)? == l::DECORATION_GEOMETRY_VERSION,
            "unknown graphical decoration geometry revision"
        );
        for coordinate in [left, top, right, bottom] {
            num(coordinate)?;
        }
        ensure!(
            l::DECORATION_PICTURE_SIZES.contains(&num(size)?),
            "unknown graphical decoration picture size"
        );
        picture(image)?;
        flag(transparent)?;
        ensure!(
            super::decoration_shape_name(&num(shape)?.to_string()).is_some()
                && num(zero_a)? == 0
                && num(zero_b)? == 0,
            "unknown graphical decoration shape or opaque tail"
        );
    }
    Ok(())
}
/// Extract the measured route point and addressing facts from the original
/// body. Counts, record tags, graph bindings and typed item headers are
/// checked. Visual payloads remain byte-for-byte in the staged body.
pub fn process_flowchart_route(plain: &[u8]) -> Result<ProcessFlowchart> {
    let row = parse_row_strict(plain)?;
    let [version, graph, n, items @ ..] = list(&row)? else {
        anyhow::bail!("invalid flowchart root")
    };
    ensure!(
        num(version)? == l::FLOWCHART_VERSION,
        "unknown flowchart root version"
    );
    let modern = scheme(graph)?;
    let n = count(n)?;
    let (trailer, items) = items
        .split_last()
        .context("missing flowchart trailing counter")?;
    ensure!(
        n > 0 && n.checked_mul(2) == Some(items.len()),
        "flowchart item count differs"
    );
    let trailer = count(trailer)?;
    ensure!(
        trailer == n || n.checked_add(1) == Some(trailer),
        "unmeasured flowchart trailing counter"
    );
    let mut ids = BTreeSet::new();
    let mut point_ids = BTreeSet::new();
    let mut uuids = BTreeSet::new();
    let mut connections = Vec::new();
    let mut points = Vec::new();
    let mut addressing = BTreeSet::new();
    for pair in items.chunks_exact(2) {
        let code = num(&pair[0])?;
        if code == l::CONNECTION {
            let body = list(&pair[1])?;
            let [
                base_record,
                version,
                from,
                branch,
                to,
                decorative,
                line_body,
            ] = body
            else {
                anyhow::bail!("invalid flowchart connection envelope")
            };
            ensure!(
                num(version)? == l::CONNECTION_VERSION,
                "unknown flowchart connection version"
            );
            let (id, _) = base(base_record)?;
            ensure!(ids.insert(id), "duplicate flowchart item number");
            ensure!(
                num(decorative)? == 0,
                "unmeasured decorative flowchart connection"
            );
            flag(branch)?;
            connections.push((num(from)?, num(to)?));
            line_geometry(line_body, modern)?;
            continue;
        }
        let &(_, version, length, shape_tail, event_count) = l::FLOWCHART_POINTS
            .iter()
            .find(|v| v.0 == code)
            .context("unmeasured flowchart item kind")?;
        let body = list(&pair[1])?;
        let [head, body_version, shape, properties @ ..] = body else {
            anyhow::bail!("invalid flowchart point wrapper")
        };
        ensure!(
            body.len() == length && num(body_version)? == version,
            "invalid flowchart point wrapper"
        );
        let [base_record, head_version, point, reserved] = list(head)? else {
            anyhow::bail!("invalid flowchart point header")
        };
        ensure!(
            num(head_version)? == l::POINT_HEAD_VERSION && num(reserved)? == 0,
            "invalid flowchart point header version"
        );
        let (id, order) = base(base_record)?;
        let uuid = identity(point)?;
        ensure!(
            ids.insert(id) && point_ids.insert(id) && uuids.insert(uuid),
            "duplicate flowchart point number or UUID"
        );
        let [shape] = list(shape)? else {
            anyhow::bail!("invalid flowchart point geometry wrapper")
        };
        let (visual, tail) = list(shape)?
            .split_first()
            .context("missing flowchart point geometry")?;
        geometry(visual, modern)?;
        let varies = code == l::CONDITION;
        ensure!(
            tail.len() == shape_tail.len() + if varies { 2 } else { 0 },
            "flowchart point geometry tail differs"
        );
        for (value, expected) in tail.iter().zip(shape_tail) {
            ensure!(num(value)? == *expected, "unknown flowchart shape tail");
        }
        for item in &tail[shape_tail.len()..] {
            num(item)?;
        }
        if code == l::ACTIVITY {
            let [explanation, group, event_list, address_list, description] = properties else {
                anyhow::bail!("invalid flowchart activity properties")
            };
            text(explanation)?;
            flag(group)?;
            events(event_list, event_count)?;
            let mut per_item = BTreeSet::new();
            let mut previous = None;
            for raw in counted(list(address_list)?)? {
                let [attribute, value] = list(raw)? else {
                    anyhow::bail!("invalid flowchart addressing binding")
                };
                let id = identity(attribute)?;
                ensure!(
                    previous.is_none_or(|old| old < id) && per_item.insert(id),
                    "duplicate or unordered flowchart addressing identity"
                );
                previous = Some(id);
                ensure!(
                    value == &super::super::types::undefined(),
                    "unmeasured flowchart addressing value"
                );
                addressing.insert(id);
            }
            text(description)?;
        } else {
            let [event_list] = properties else {
                anyhow::bail!("invalid flowchart event list")
            };
            events(event_list, event_count)?;
        }
        points.push(RoutePoint { uuid, order });
    }
    ensure!(
        !points.is_empty()
            && connections
                .iter()
                .all(|(from, to)| point_ids.contains(from) && point_ids.contains(to)),
        "unbound flowchart connection endpoint"
    );
    points.sort_by_key(|point| point.order);
    Ok(ProcessFlowchart { points, addressing })
}
