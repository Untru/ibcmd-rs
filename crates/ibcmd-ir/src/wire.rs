//! Primitive wire readers shared by the metadata, XML and service-cache codecs.

use anyhow::{Result, anyhow};
use ibcmd_restructure::brace::Brace;

use crate::ir::LocalizedText;

pub(crate) fn as_list<'a>(node: &'a Brace, label: &str) -> Result<&'a [Brace]> {
    node.as_list()
        .ok_or_else(|| anyhow!("{label}: expected brace list"))
}

pub(crate) fn item<'a>(items: &'a [Brace], index: usize, label: &str) -> Result<&'a Brace> {
    items
        .get(index)
        .ok_or_else(|| anyhow!("{label}: missing element at index {index}"))
}

pub(crate) fn as_atom<'a>(node: &'a Brace, label: &str) -> Result<&'a str> {
    node.as_atom()
        .ok_or_else(|| anyhow!("{label}: expected atom"))
}

pub(crate) fn as_str<'a>(node: &'a Brace, label: &str) -> Result<&'a str> {
    node.as_str()
        .ok_or_else(|| anyhow!("{label}: expected quoted string"))
}

pub(crate) fn as_i64(node: &Brace, label: &str) -> Result<i64> {
    as_atom(node, label)?
        .parse::<i64>()
        .map_err(|_| anyhow!("{label}: expected integer"))
}

pub fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

pub(crate) fn to_lf(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n")
    } else {
        text.to_owned()
    }
}

/// Field and typed-value counts are signed on input. Header synonyms instead
/// parse an unsigned count and report header-specific errors.
pub(crate) fn localized_list<'a>(node: &'a Brace, label: &str) -> Result<(&'a [Brace], usize)> {
    let items = as_list(node, label)?;
    let count = usize::try_from(as_i64(item(items, 0, label)?, label)?)
        .map_err(|_| anyhow!("{label}: negative localized count"))?;
    Ok((items, count))
}

/// Each wire format checks the declared count before decoding its pairs.
pub(crate) fn decode_localized_pairs(
    items: &[Brace],
    string: impl Fn(&Brace) -> Result<&str>,
) -> Result<LocalizedText> {
    let (pairs, remainder) = items.as_chunks::<2>();
    debug_assert!(remainder.is_empty());
    pairs
        .iter()
        .map(|[lang, text]| Ok((string(lang)?.to_owned(), to_lf(string(text)?))))
        .collect()
}

pub(crate) fn encode_localized(values: &[(String, String)]) -> Brace {
    let mut items = Vec::with_capacity(1 + values.len() * 2);
    items.push(Brace::num(values.len() as i64));
    for (lang, text) in values {
        items.push(Brace::str(lang));
        items.push(Brace::str(text.replace('\n', "\r\n")));
    }
    Brace::list(items)
}
