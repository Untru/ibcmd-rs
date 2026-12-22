//! Shared metadata header, localized value and enum decoders.

use anyhow::{Result, anyhow, bail};

use super::super::brace::Brace;
use super::{Build, atom, el, item, leaf, list, number, short, string, xml_text};
use crate::metadata_model::xml::Element;

/// `{3,{1,0,<uuid>},"Name",<synonym>,"Comment",0,0,<nil>,0}`.
pub(crate) struct Header {
    pub uuid: String,
    pub name: String,
    pub synonym: Brace,
    pub comment: String,
}

/// Whether `items` has the structural shape of a supported md header.
/// Revision V4 is variable-length; its counts are validated by the codec.
pub(crate) fn header_layout(items: &[Brace]) -> bool {
    use ibcmd_format_schema::md_object::MdHeaderRevision;
    let Some(tag) = items.first().and_then(Brace::as_atom) else {
        return false;
    };
    match MdHeaderRevision::from_tag(tag) {
        Some(MdHeaderRevision::V3) => items.len() == 9,
        Some(MdHeaderRevision::V4) => {
            items.len() >= 11
                && items.get(1).and_then(Brace::as_list).is_some_and(|id| {
                    id.len() == 3
                        && id[1]
                            .as_atom()
                            .is_some_and(MdHeaderRevision::is_identity_zero)
                })
                && items.get(2).and_then(Brace::as_str).is_some()
                && items.get(3).and_then(Brace::as_list).is_some()
                && items.get(4).and_then(Brace::as_str).is_some()
        }
        _ => false,
    }
}

pub(crate) fn header(node: &Brace) -> Result<Header> {
    let raw = list(node)?;
    let items = if raw.len() == 2 && raw[0].as_atom() == Some("0") && raw[1].as_list().is_some() {
        list(&raw[1])?
    } else {
        raw
    };
    let decoded = ibcmd_ir::md_header::MdObjectHeader::decode(node)?;
    // The legacy exporter preserves the stored synonym bytes verbatim: a
    // multiline string may hold a stored CRLF (`\r\r\n` in the row), while the
    // canonical IR header value is LF-normalized.
    let synonym = items
        .get(3)
        .cloned()
        .unwrap_or_else(|| crate::metadata_model::common::localized_brace(&decoded.synonym));
    Ok(Header {
        uuid: decoded.uuid,
        name: decoded.name,
        synonym,
        comment: decoded.comment,
    })
}

/// `{N,"lang","text",...}` -> `<qname><v8:item><v8:lang/><v8:content/></v8:item>...`.
pub(crate) fn localized_element(qname: &str, node: &Brace) -> Result<Element> {
    let items = list(node)?;
    let count = usize::try_from(number(item(items, 0)?)?)
        .map_err(|_| anyhow!("invalid localized string count {}", short(node)))?;
    let expected_len = count
        .checked_mul(2)
        .and_then(|value| value.checked_add(1))
        .ok_or_else(|| anyhow!("localized string count overflows {}", short(node)))?;
    if items.len() != expected_len {
        bail!("bad localized string {}", short(node));
    }
    let mut element = el(qname);
    for pair in items[1..].chunks(2) {
        element.children.push(
            el("v8:item")
                .child(leaf("v8:lang", string(&pair[0])?))
                .child(leaf("v8:content", xml_text(string(&pair[1])?))),
        );
    }
    Ok(element)
}

/// A decoded value outside its schema's domain cannot be converted by a
/// permissive fallback without losing its meaning. Keep this distinct from
/// an unimplemented model layout, which may still have a legacy writer.
#[doc(hidden)]
pub use ibcmd_ir::ir::InvalidWireValue as UnsupportedDescriptorValue;

/// `0`/`1` -> `false`/`true`.
pub(crate) fn bool_text(node: &Brace) -> Result<&'static str> {
    match atom(node).map_err(|_| UnsupportedDescriptorValue::Boolean(short(node)))? {
        "0" => Ok("false"),
        "1" => Ok("true"),
        other => Err(UnsupportedDescriptorValue::Boolean(other.to_string()).into()),
    }
}

/// A stored code -> its XML spelling.
pub(crate) fn code_text(node: &Brace, table: &[(&'static str, i64)]) -> Result<&'static str> {
    let code =
        number(node).map_err(|_| UnsupportedDescriptorValue::NonNumericEnumeration(short(node)))?;
    table
        .iter()
        .find_map(|(name, value)| (*value == code).then_some(*name))
        .ok_or_else(|| UnsupportedDescriptorValue::Enumeration(code).into())
}
