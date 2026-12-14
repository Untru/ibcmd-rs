//! HTML data/RCDATA character-reference decoding, rather than XML escaping.
use crate::help_html_entities::{HTML_ENTITIES, HTML_ENTITY_MAX_LENGTH, HTML_LEGACY_ENTITIES};
use std::borrow::Cow;

pub(super) fn decode(text: &str) -> Cow<'_, str> {
    if !text.contains('&') {
        return Cow::Borrowed(text);
    }
    let mut output = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        output.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        if let Some((value, consumed)) = numeric(rest) {
            output.push(value);
            rest = &rest[consumed..];
        } else if let Some((value, consumed)) = named(rest) {
            output.push_str(value);
            rest = &rest[consumed..];
        } else {
            // An ambiguous or isolated ampersand is ordinary HTML data.
            output.push('&');
        }
    }
    output.push_str(rest);
    Cow::Owned(output)
}

fn lookup(name: &str) -> Option<&'static str> {
    HTML_ENTITIES
        .binary_search_by_key(&name, |(key, _)| *key)
        .ok()
        .map(|at| HTML_ENTITIES[at].1)
}

fn named(input: &str) -> Option<(&'static str, usize)> {
    let length = input
        .bytes()
        .take(HTML_ENTITY_MAX_LENGTH)
        .take_while(u8::is_ascii_alphanumeric)
        .count();
    // The longest registered name determines the reference. A missing
    // semicolon is recognized only for names in the standard's legacy set.
    for end in (1..=length).rev() {
        let name = &input[..end];
        if input.as_bytes().get(end) == Some(&b';')
            && let Some(value) = lookup(name)
        {
            return Some((value, end + 1));
        }
        if HTML_LEGACY_ENTITIES.binary_search(&name).is_ok() {
            return lookup(name).map(|value| (value, end));
        }
    }
    None
}

fn numeric(input: &str) -> Option<(char, usize)> {
    let rest = input.strip_prefix('#')?;
    let (digits, radix, prefix) = if let Some(digits) = rest.strip_prefix(['x', 'X']) {
        (digits, 16, 2)
    } else {
        (rest, 10, 1)
    };
    let mut length = 0;
    let mut value = Some(0u32);
    for byte in digits.bytes() {
        let Some(digit) = char::from(byte).to_digit(radix) else {
            break;
        };
        length += 1;
        value = value.and_then(|n| n.checked_mul(radix)?.checked_add(digit));
    }
    if length == 0 {
        return None;
    }
    let consumed = prefix + length + usize::from(digits.as_bytes().get(length) == Some(&b';'));
    Some((numeric_scalar(value), consumed))
}

fn numeric_scalar(value: Option<u32>) -> char {
    // The HTML numeric reference end state remaps these C1 values to their
    // historical Windows-1252 characters; other C1 values remain themselves.
    const C1: [u32; 32] = [
        0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039,
        0x152, 0x8d, 0x17d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
        0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178,
    ];
    let value = match value {
        None | Some(0) => return '\u{fffd}',
        Some(value @ 0x80..=0x9f) => C1[(value - 0x80) as usize],
        Some(value) => value,
    };
    char::from_u32(value).unwrap_or('\u{fffd}')
}
