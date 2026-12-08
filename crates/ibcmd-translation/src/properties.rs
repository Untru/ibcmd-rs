use crate::DictionaryError;
use std::{borrow::Cow, path::Path};

pub(crate) struct Property {
    pub(crate) line: usize,
    pub(crate) key: String,
    pub(crate) key_separators: Vec<usize>,
    pub(crate) value: String,
}

pub(crate) fn normalize(text: &str) -> Cow<'_, str> {
    let text = text.trim_start_matches('\u{feff}');
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

pub(crate) fn parse(
    path: &Path,
    text: &str,
    language_tool_lstr: bool,
) -> Result<Vec<Property>, DictionaryError> {
    let mut properties = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((number, raw)) = lines.next() {
        let line = raw.trim_start_matches(is_separator_space);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let number = number + 1;
        let mut natural_line = line;
        let mut logical_line = String::new();
        while has_continuation(natural_line) {
            logical_line.push_str(&natural_line[..natural_line.len() - 1]);
            let Some((_, next)) = lines.next() else {
                if language_tool_lstr {
                    // LineReader drops the pending backslash when it reaches EOF.
                    natural_line = "";
                    break;
                }
                return Err(DictionaryError::at(
                    path,
                    number,
                    "unterminated line continuation",
                ));
            };
            natural_line = next.trim_start_matches(is_separator_space);
        }
        logical_line.push_str(natural_line);
        let (key, value) = split_property(&logical_line);
        let mut key_separators = Vec::new();
        let key = unescape(key, language_tool_lstr, Some(&mut key_separators))
            .map_err(|reason| DictionaryError::at(path, number, reason))?;
        let value = unescape(value, language_tool_lstr, None)
            .map_err(|reason| DictionaryError::at(path, number, reason))?;
        if key.is_empty() {
            return Err(DictionaryError::at(path, number, "empty translation key"));
        }
        properties.push(Property {
            line: number,
            key,
            key_separators,
            value,
        });
    }
    Ok(properties)
}

pub(crate) fn is_separator_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{c}')
}

fn has_continuation(line: &str) -> bool {
    line.bytes().rev().take_while(|b| *b == b'\\').count() % 2 == 1
}

fn split_property(line: &str) -> (&str, &str) {
    let mut escaped = false;
    for (index, c) in line.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '=' || c == ':' {
            return (
                &line[..index],
                line[index + 1..].trim_start_matches(is_separator_space),
            );
        } else if is_separator_space(c) {
            let after_space = line[index..].trim_start_matches(is_separator_space);
            let value = after_space.strip_prefix(['=', ':']).unwrap_or(after_space);
            return (&line[..index], value.trim_start_matches(is_separator_space));
        }
    }
    (line, "")
}

fn unescape(
    text: &str,
    language_tool_lstr: bool,
    mut separators: Option<&mut Vec<usize>>,
) -> Result<String, &'static str> {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars();
    let mut dots_seen = 0;
    while let Some(c) = chars.next() {
        if c != '\\' {
            if c == '.' {
                if let Some(separators) = separators.as_deref_mut() {
                    separators.push(dots_seen);
                }
                dots_seen += 1;
            }
            output.push(c);
            continue;
        }
        let replacement = match chars.next() {
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some('f') => '\u{c}',
            Some('u') if !language_tool_lstr => decode_unicode(&mut chars)?,
            Some(escaped) => escaped,
            None => return Err("unterminated escape"),
        };
        dots_seen += usize::from(replacement == '.');
        output.push(replacement);
    }
    Ok(output)
}

fn decode_unicode(chars: &mut std::str::Chars<'_>) -> Result<char, &'static str> {
    let first = read_utf16_unit(chars)?;
    if !(0xd800..=0xdbff).contains(&first) {
        return char::from_u32(u32::from(first)).ok_or("unpaired UTF-16 surrogate");
    }
    if chars.next() != Some('\\') || chars.next() != Some('u') {
        return Err("unpaired UTF-16 surrogate");
    }
    let second = read_utf16_unit(chars)?;
    char::decode_utf16([first, second])
        .next()
        .expect("two input units")
        .map_err(|_| "unpaired UTF-16 surrogate")
}

fn read_utf16_unit(chars: &mut std::str::Chars<'_>) -> Result<u16, &'static str> {
    let mut unit = 0;
    for _ in 0..4 {
        let digit = chars
            .next()
            .and_then(|c| c.to_digit(16))
            .ok_or("invalid Unicode escape")?;
        unit = (unit << 4) | digit as u16;
    }
    Ok(unit)
}
