//! The platform's brace text as a plain tree.
//!
//! Every stored metadata descriptor row follows one layout rule, so a tree
//! needs no formatting flags: CRLF before every nested list's `{`, and CRLF
//! before a list's `}` when its last element is a list. The row starts with a
//! UTF-8 BOM.

use anyhow::{Result, anyhow, bail};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Brace {
    /// `{a,b,...}`
    List(Vec<Brace>),
    /// A quoted string; holds the text without quotes or `""` escapes.
    Str(String),
    /// A bare token: number, uuid, `N`, ...
    Atom(String),
}

/// `list![a, b, ...]` builds a `Brace::List` from `Brace` values.
#[macro_export]
macro_rules! brace_list {
    ($($item:expr),* $(,)?) => {
        $crate::brace::Brace::List(vec![$($item),*])
    };
}

pub const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";

impl Brace {
    pub fn list(items: Vec<Brace>) -> Self {
        Brace::List(items)
    }
    pub fn atom(value: impl ToString) -> Self {
        Brace::Atom(value.to_string())
    }
    pub fn str(value: impl Into<String>) -> Self {
        Brace::Str(value.into())
    }
    pub fn num(value: i64) -> Self {
        Brace::Atom(value.to_string())
    }
    /// `1` / `0`.
    pub fn flag(value: bool) -> Self {
        Brace::Atom(if value { "1" } else { "0" }.to_string())
    }
    pub fn uuid(value: &str) -> Self {
        Brace::Atom(value.to_ascii_lowercase())
    }
    pub fn nil_uuid() -> Self {
        Brace::Atom(NIL_UUID.to_string())
    }

    pub fn as_list(&self) -> Option<&[Brace]> {
        match self {
            Brace::List(items) => Some(items),
            _ => None,
        }
    }
    pub fn as_list_mut(&mut self) -> Option<&mut Vec<Brace>> {
        match self {
            Brace::List(items) => Some(items),
            _ => None,
        }
    }
    pub fn as_atom(&self) -> Option<&str> {
        match self {
            Brace::Atom(value) => Some(value),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Brace::Str(value) => Some(value),
            _ => None,
        }
    }
    /// The element at a path of indexes (`&[1, 2]` = third element of the
    /// second element).
    pub fn at(&self, path: &[usize]) -> Option<&Brace> {
        let mut node = self;
        for index in path {
            node = node.as_list()?.get(*index)?;
        }
        Some(node)
    }
}

/// Check a native counted localized-string list without copying its text.
/// Counts must describe all pairs, and each language and content is quoted.
pub fn validate_counted_localized_strings(node: &Brace) -> Result<()> {
    let fields = node
        .as_list()
        .ok_or_else(|| anyhow!("localized string is not a list"))?;
    let Some((count, pairs)) = fields.split_first() else {
        bail!("localized string has no count");
    };
    let count = count
        .as_atom()
        .and_then(|n| n.parse::<usize>().ok())
        .ok_or_else(|| anyhow!("localized string count is invalid"))?;
    if count.checked_mul(2) != Some(pairs.len()) {
        bail!("localized string count does not match its members");
    }
    if pairs.iter().any(|value| value.as_str().is_none()) {
        bail!("localized string member is not quoted text");
    }
    Ok(())
}

/// The stored row: BOM + text.
pub fn serialize_row(root: &Brace) -> Vec<u8> {
    let mut out = String::with_capacity(4096);
    out.push('\u{feff}');
    write_node(&mut out, root, false);
    out.into_bytes()
}

/// The text without BOM (for nested payloads and tests).
pub fn serialize(root: &Brace) -> String {
    let mut out = String::with_capacity(1024);
    write_node(&mut out, root, false);
    out
}

fn write_node(out: &mut String, node: &Brace, nested: bool) {
    match node {
        Brace::Atom(value) => out.push_str(value),
        Brace::Str(value) => {
            out.push('"');
            for ch in value.chars() {
                if ch == '"' {
                    out.push('"');
                }
                out.push(ch);
            }
            out.push('"');
        }
        Brace::List(items) => {
            if nested {
                out.push_str("\r\n");
            }
            out.push('{');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_node(out, item, true);
            }
            if matches!(items.last(), Some(Brace::List(_))) {
                out.push_str("\r\n");
            }
            out.push('}');
        }
    }
}

/// Parses a stored row (BOM optional).
pub fn parse_row(bytes: &[u8]) -> Result<Brace> {
    parse_row_with_policy(bytes, false)
}

/// Parses a complete stored row with mandatory delimiters and no empty fields.
/// Quoted empty strings and empty lists remain values. The legacy reader keeps
/// its permissive framing for callers that do not use descriptor admission.
pub fn parse_row_strict(bytes: &[u8]) -> Result<Brace> {
    parse_row_with_policy(bytes, true)
}

fn parse_row_with_policy(bytes: &[u8], strict: bool) -> Result<Brace> {
    let text = std::str::from_utf8(bytes).map_err(|error| anyhow!("row is not UTF-8: {error}"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let bytes = text.as_bytes();
    let mut position = skip_space(bytes, 0);
    let (root, end) = parse_list(text, position, strict)?;
    position = skip_space(bytes, end);
    if position != bytes.len() {
        bail!("trailing text after the row at byte {position}");
    }
    Ok(root)
}

fn skip_space(bytes: &[u8], mut position: usize) -> usize {
    while position < bytes.len() && matches!(bytes[position], b'\r' | b'\n' | b' ' | b'\t') {
        position += 1;
    }
    position
}

/// A native `#base64:` atom is the sole bare token that carries internal
/// physical line breaks. The platform wraps payloads at 64 base64 characters
/// with CR CR LF. Keep those bytes as part of one atom; never allow general
/// whitespace to substitute for a field delimiter in strict mode.
fn wrapped_base64_end(text: &str, start: usize) -> Result<usize> {
    let bytes = text.as_bytes();
    let mut position = start + "#base64:".len();
    let mut column = 0usize;
    while let Some(&byte) = bytes.get(position) {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'/' | b'=' => {
                column = column
                    .checked_add(1)
                    .ok_or_else(|| anyhow!("base64 column overflow"))?;
                position += 1;
            }
            b'\r' if bytes[position..].starts_with(b"\r\r\n") => {
                if column != 64 {
                    bail!("invalid wrapped base64 line at byte {position}");
                }
                position += 3;
                column = 0;
            }
            b',' | b'}' | b' ' | b'\t' | b'\r' | b'\n' => return Ok(position),
            _ => bail!("invalid base64 token at byte {position}"),
        }
    }
    Ok(position)
}

fn parse_list(text: &str, start: usize, strict: bool) -> Result<(Brace, usize)> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'{') {
        bail!("expected '{{' at byte {start}");
    }
    let mut items = Vec::new();
    let mut position = start + 1;
    let mut token_start: Option<usize> = None;
    let mut needs_separator = false;
    let mut after_separator = false;
    loop {
        let Some(&byte) = bytes.get(position) else {
            bail!("unclosed list opened at byte {start}");
        };
        if strict
            && byte == b'#'
            && token_start.is_none()
            && bytes[position..].starts_with(b"#base64:")
        {
            if needs_separator {
                bail!("missing field delimiter at byte {position}");
            }
            let end = wrapped_base64_end(text, position)?;
            items.push(Brace::Atom(text[position..end].to_owned()));
            position = end;
            needs_separator = true;
            after_separator = false;
            continue;
        }
        match byte {
            b'{' => {
                if strict && (needs_separator || token_start.is_some()) {
                    bail!("missing field delimiter at byte {position}");
                }
                let (child, end) = parse_list(text, position, strict)?;
                items.push(child);
                position = end;
                needs_separator = true;
                after_separator = false;
            }
            b'"' => {
                if strict && (needs_separator || token_start.is_some()) {
                    bail!("missing field delimiter at byte {position}");
                }
                let mut value = String::new();
                let mut cursor = position + 1;
                let mut segment = cursor;
                loop {
                    match bytes.get(cursor) {
                        None => bail!("unclosed string at byte {position}"),
                        Some(b'"') if bytes.get(cursor + 1) == Some(&b'"') => {
                            value.push_str(&text[segment..cursor + 1]);
                            cursor += 2;
                            segment = cursor;
                        }
                        Some(b'"') => {
                            value.push_str(&text[segment..cursor]);
                            break;
                        }
                        Some(_) => cursor += 1,
                    }
                }
                items.push(Brace::Str(value));
                position = cursor + 1;
                needs_separator = true;
                after_separator = false;
            }
            b',' | b'}' => {
                if let Some(begin) = token_start.take() {
                    items.push(Brace::Atom(text[begin..position].trim().to_string()));
                    needs_separator = true;
                    after_separator = false;
                }
                if strict
                    && ((byte == b',' && !needs_separator) || (byte == b'}' && after_separator))
                {
                    bail!("empty field at byte {position}");
                }
                position += 1;
                if byte == b'}' {
                    return Ok((Brace::List(items), position));
                }
                needs_separator = false;
                after_separator = true;
            }
            b'\r' | b'\n' | b' ' | b'\t' if strict => {
                if let Some(begin) = token_start.take() {
                    items.push(Brace::Atom(text[begin..position].to_string()));
                    needs_separator = true;
                    after_separator = false;
                }
                position += 1;
            }
            b'\r' | b'\n' => position += 1,
            _ => {
                if strict && needs_separator {
                    bail!("missing field delimiter at byte {position}");
                }
                if token_start.is_none() {
                    token_start = Some(position);
                }
                position += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_the_layout_rule() {
        let text = "\u{feff}{1,\r\n{16,\r\n{\"Pattern\",\r\n{\"S\",15,1}\r\n}\r\n},0,\"a\"\"b\",\r\n{0}\r\n}";
        let tree = parse_row(text.as_bytes()).unwrap();
        assert_eq!(String::from_utf8(serialize_row(&tree)).unwrap(), text);
        assert_eq!(tree.at(&[2]), Some(&Brace::Atom("0".into())));
        assert_eq!(tree.at(&[3]), Some(&Brace::Str("a\"b".into())));
    }

    #[test]
    fn strict_framing_accepts_quoted_values_bom_and_native_whitespace() {
        let text =
            "\u{feff}\r\n {\t1,\r\n{\"Русский, \"\"имя\"\"\",\"English\",\"\"}, {}, 0\t}\r\n";
        let tree = parse_row_strict(text.as_bytes()).unwrap();
        assert_eq!(tree.at(&[1, 0]), Some(&Brace::str("Русский, \"имя\"")));
        assert_eq!(tree.at(&[1, 2]), Some(&Brace::str("")));
        assert_eq!(tree.at(&[2]), Some(&Brace::list(vec![])));
        assert_eq!(parse_row_strict(&serialize_row(&tree)).unwrap(), tree);
    }

    #[test]
    fn strict_framing_refuses_empty_fields_adjacent_values_and_trailing_tokens() {
        for text in [
            "{,}",
            "{,0}",
            "{0,}",
            "{0,,1}",
            "{0, ,1}",
            "{{0}{1}}",
            "{0{1}}",
            "{{0}1}",
            "{\"A\"{0}}",
            "{{0}\"A\"}",
            "{0\"A\"}",
            "{\"A\"0}",
            "{0 1}",
            "{0}\"trailing\"",
            "{0}{}",
        ] {
            assert!(parse_row_strict(text.as_bytes()).is_err(), "{text}");
        }
    }

    #[test]
    fn strict_native_wrapped_base64_atom_retains_the_complete_payload() {
        let token = format!("#base64:{}\r\r\nYWJjZA==", "A".repeat(64));
        let text = format!("{{1,{{{token}}},2}}");
        let tree = parse_row_strict(text.as_bytes()).unwrap();
        assert_eq!(tree.at(&[1, 0]), Some(&Brace::atom(&token)));
        assert_eq!(parse_row_strict(&serialize_row(&tree)).unwrap(), tree);
        for bad in [
            format!("{{#base64:{}\r\nYWJjZA==}}", "A".repeat(64)),
            format!("{{#base64:{}\r\r\nYWJjZA==}}", "A".repeat(63)),
            "{#base64:YWJjZA== 2}".to_owned(),
            "{#base64:YWJjZA==_}".to_owned(),
        ] {
            assert!(
                parse_row_strict(bad.as_bytes()).is_err(),
                "invalid base64 framing: {bad:?}"
            );
        }
    }

    #[test]
    fn legacy_framing_remains_permissive() {
        for text in ["{{0}{1}}", "{\"A\"{0}}", "{0,,1}"] {
            assert!(parse_row(text.as_bytes()).is_ok(), "{text}");
            assert!(parse_row_strict(text.as_bytes()).is_err(), "{text}");
        }
    }
}
