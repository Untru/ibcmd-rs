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
/// Every known header revision (including legacy V0-V2) is validated by the
/// schema-driven header codec rather than by hard-coded revision branches.
pub(crate) fn header_layout(items: &[Brace]) -> bool {
    ibcmd_ir::md_header::MdObjectHeader::decode(&Brace::List(items.to_vec())).is_ok()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::brace::parse_row;

    #[test]
    fn header_layout_accepts_every_known_md_header_revision() {
        let uuid = "11111111-1111-4111-8111-111111111111";
        let nil = "00000000-0000-0000-0000-000000000000";
        for raw in [
            format!(r#"{{0,{{0,0,{uuid}}},"Sample",{{0}},""}}"#),
            format!(r#"{{1,{{0,0,{uuid}}},"Sample",{{0}},"",0,0}}"#),
            format!(r#"{{2,{{1,0,{uuid}}},"Sample",{{0}},"",0,0,{nil}}}"#),
            format!(r#"{{3,{{1,0,{uuid}}},"Sample",{{0}},"",0,0,{nil},0}}"#),
        ] {
            let row = parse_row(raw.as_bytes()).unwrap();
            assert!(header_layout(row.as_list().unwrap()), "{raw}");
        }
        for malformed in [
            r#"{0,{0,0,11111111-1111-4111-8111-111111111111},"Sample",{0}}"#.to_owned(),
            r#"{1,{1,0,11111111-1111-4111-8111-111111111111},"Sample",{0},"",0}"#.to_owned(),
            r#"{2,{1,0,11111111-1111-4111-8111-111111111111},"Sample",{0},"",0,0}"#.to_owned(),
        ] {
            let row = parse_row(malformed.as_bytes()).unwrap();
            assert!(!header_layout(row.as_list().unwrap()), "{malformed}");
        }
    }
}
