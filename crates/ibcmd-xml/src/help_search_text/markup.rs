//! Lexical HTML fragments, with raw-text boundaries independent of XML syntax.
//! The tokenizer needs no DOM, resource loading, or script evaluation.
use super::{HelpSearchTextError, problem};

pub(super) enum Fragment<'a> {
    Text(&'a str),
    Cdata(&'a str),
    Boundary,
    Tag {
        name: &'a str,
        closing: bool,
        empty: bool,
    },
}

pub(super) fn space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | 0x0c)
}

fn name_boundary(byte: u8) -> bool {
    space(byte) || matches!(byte, b'/' | b'>')
}

/// Consume one text fragment or markup boundary. A less-than sign which
/// cannot begin an HTML tag is ordinary text, not an XML parsing error.
pub(super) fn next(input: &str) -> Result<(Fragment<'_>, &str), HelpSearchTextError> {
    let at = input.find('<').unwrap_or(input.len());
    if at != 0 {
        return Ok((Fragment::Text(&input[..at]), &input[at..]));
    }
    if let Some(body) = input.strip_prefix("<!--") {
        let tail = if let Some(tail) = body.strip_prefix('>') {
            tail
        } else if let Some(tail) = body.strip_prefix("->") {
            tail
        } else {
            let close = body.as_bytes().iter().enumerate().find_map(|(at, byte)| {
                if *byte != b'-' {
                    return None;
                }
                let tail = &body[at..];
                if tail.starts_with("-->") {
                    Some((at, 3))
                } else if tail.starts_with("--!>") {
                    Some((at, 4))
                } else {
                    None
                }
            });
            close.map_or("", |(at, length)| &body[at + length..])
        };
        return Ok((Fragment::Boundary, tail));
    }
    // Legacy stored Help may carry XML-style CDATA. It represents literal
    // text and must not be reinterpreted as markup or character references.
    if let Some(body) = input.strip_prefix("<![CDATA[") {
        let (text, tail) = body
            .split_once("]]>")
            .ok_or_else(|| problem("unterminated Help CDATA".into()))?;
        return Ok((Fragment::Cdata(text), tail));
    }
    if input.starts_with("<!") || input.starts_with("<?") {
        let declaration = &input[2..];
        let tail = if starts_ascii(declaration, "doctype") {
            declaration_end(declaration)?
        } else {
            declaration.split_once('>').map_or("", |(_, tail)| tail)
        };
        return Ok((Fragment::Boundary, tail));
    }
    let (body, closing) = if let Some(body) = input.strip_prefix("</") {
        (body, true)
    } else {
        (&input[1..], false)
    };
    if !body.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) {
        return Ok((Fragment::Text(&input[..1]), &input[1..]));
    }
    let end = body
        .as_bytes()
        .iter()
        .position(|byte| name_boundary(*byte))
        .unwrap_or(body.len());
    let (tail, empty) = tag_end(&body[end..])?;
    Ok((
        Fragment::Tag {
            name: &body[..end],
            closing,
            empty,
        },
        tail,
    ))
}

/// The HTML attribute-value states distinguish a slash inside an unquoted
/// value from a self-closing marker and ignore `>` inside quoted values.
#[derive(Clone, Copy)]
enum Attribute {
    BeforeName,
    Name,
    AfterName,
    BeforeValue,
    Quoted(u8),
    Unquoted,
    AfterValue,
    Solidus,
}

fn tag_end(input: &str) -> Result<(&str, bool), HelpSearchTextError> {
    use Attribute::*;
    let mut state = BeforeName;
    for (at, byte) in input.bytes().enumerate() {
        if let Quoted(quote) = state {
            if byte == quote {
                state = AfterValue;
            }
            continue;
        }
        if byte == b'>' {
            return Ok((&input[at + 1..], matches!(state, Solidus)));
        }
        state = match state {
            BeforeName | Name | AfterName => match byte {
                b'=' => BeforeValue,
                b'/' => Solidus,
                byte if space(byte) && matches!(state, BeforeName) => BeforeName,
                byte if space(byte) => AfterName,
                _ => Name,
            },
            BeforeValue => match byte {
                b'\'' | b'"' => Quoted(byte),
                byte if space(byte) => BeforeValue,
                _ => Unquoted,
            },
            Unquoted if space(byte) => BeforeName,
            Unquoted => Unquoted,
            AfterValue | Solidus => match byte {
                b'/' => Solidus,
                byte if space(byte) => BeforeName,
                _ => Name,
            },
            Quoted(_) => unreachable!("quoted values handled above"),
        };
    }
    Err(problem("unterminated Help HTML tag".into()))
}

fn declaration_end(input: &str) -> Result<&str, HelpSearchTextError> {
    let mut quote = None;
    for (at, byte) in input.bytes().enumerate() {
        match quote {
            Some(active) if active == byte => quote = None,
            Some(_) => {}
            None if matches!(byte, b'\'' | b'"') => quote = Some(byte),
            None if byte == b'>' => return Ok(&input[at + 1..]),
            None => {}
        }
    }
    Err(problem("unterminated Help HTML declaration".into()))
}

fn starts_ascii(input: &str, expected: &str) -> bool {
    input
        .as_bytes()
        .get(..expected.len())
        .is_some_and(|bytes| bytes.eq_ignore_ascii_case(expected.as_bytes()))
}

fn after_name<'a>(input: &'a str, name: &str) -> Option<&'a str> {
    if !starts_ascii(input, name) {
        return None;
    }
    let tail = &input[name.len()..];
    tail.as_bytes()
        .first()
        .is_some_and(|byte| name_boundary(*byte))
        .then_some(tail)
}

/// RCDATA/RAWTEXT end only at an appropriate ASCII-case-insensitive end tag;
/// `<` in the intervening content is not parsed as another element.
pub(super) fn raw<'a>(
    input: &'a str,
    name: &str,
) -> Result<(&'a str, &'a str), HelpSearchTextError> {
    for (at, _) in input.match_indices("</") {
        if let Some(close) = after_name(&input[at + 2..], name) {
            let (tail, _) = tag_end(close)?;
            return Ok((&input[..at], tail));
        }
    }
    Ok((input, ""))
}

/// Template contents are inert and may hold nested markup, including titles
/// and scripts. Walk their lexical boundaries iteratively so none can change
/// the outer document's title, head state, or subsequent visible text.
pub(super) fn template(mut input: &str) -> Result<&str, HelpSearchTextError> {
    let mut depth = 1usize;
    while !input.is_empty() {
        let (fragment, tail) = next(input)?;
        input = tail;
        let Fragment::Tag {
            name,
            closing,
            empty,
        } = fragment
        else {
            continue;
        };
        let kind = name.to_ascii_lowercase();
        if kind == "template" {
            if closing {
                depth -= 1;
                if depth == 0 {
                    return Ok(input);
                }
            } else if !empty {
                depth = depth
                    .checked_add(1)
                    .ok_or_else(|| problem("Help template nesting overflow".into()))?;
            }
        } else if !closing && !empty {
            match kind.as_str() {
                "script" => input = script(input)?,
                "title" | "textarea" | "style" | "xmp" | "iframe" | "noembed" | "noframes" => {
                    input = raw(input, &kind)?.1;
                }
                "plaintext" => return Ok(""),
                _ => {}
            }
        }
    }
    Ok("")
}

/// Script data also has escaped and double-escaped states. In the latter,
/// `</script` leaves the double-escaped state instead of ending the element.
/// Only recognizing the first matching text would expose hidden JS words.
pub(super) fn script(input: &str) -> Result<&str, HelpSearchTextError> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum State {
        Data,
        Escaped,
        DoubleEscaped,
    }
    let mut state = State::Data;
    let mut dashes = 0;
    let mut at = 0;
    while let Some(&byte) = input.as_bytes().get(at) {
        if byte == b'<' {
            let rest = &input[at + 1..];
            if let Some(close) = rest
                .strip_prefix('/')
                .and_then(|close| after_name(close, "script"))
            {
                if state != State::DoubleEscaped {
                    return tag_end(close).map(|(tail, _)| tail);
                }
                state = State::Escaped;
                at += "</script".len();
                dashes = 0;
                continue;
            }
            if state == State::Data && rest.starts_with("!--") {
                state = State::Escaped;
                at += "<!--".len();
                dashes = 2;
                continue;
            }
            if state == State::Escaped && after_name(rest, "script").is_some() {
                state = State::DoubleEscaped;
                at += "<script".len();
                dashes = 0;
                continue;
            }
        }
        if state != State::Data {
            if byte == b'-' {
                dashes = (dashes + 1).min(2);
            } else {
                if dashes == 2 && byte == b'>' {
                    state = State::Data;
                }
                dashes = 0;
            }
        }
        at += 1;
    }
    Ok("")
}
