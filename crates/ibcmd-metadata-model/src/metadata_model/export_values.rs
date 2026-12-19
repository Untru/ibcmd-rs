//! Shared metadata header, localized values, enum and reference decoders.

use anyhow::{Result, anyhow, bail};

use super::super::brace::Brace;
use super::{
    Build, NameIndex, atom, el, is_nil, item, leaf, list, number, short, string, xml_text,
};
use crate::metadata_model::xml::Element;

pub(crate) use crate::metadata_model::attribute::export::attribute_header;
pub(crate) use crate::metadata_model::types::export::type_element;

/// `{3,{1,0,<uuid>},"Name",<synonym>,"Comment",0,0,<nil>,0}`.
pub(crate) struct Header {
    pub uuid: String,
    pub name: String,
    pub synonym: Brace,
    pub comment: String,
}

/// Revision 4 retains the nine legacy members and appends two flags.
/// Only the default pair measured in the 8.5.4 corpus can be projected.
pub(crate) fn header_layout(items: &[Brace]) -> bool {
    use ibcmd_schema::metadata_record_upgrades::file_854 as layout;
    let Some(tag) = items.first() else {
        return false;
    };
    (*tag == Brace::num(layout::HEADER_REVISION) && items.len() == layout::HEADER_MEMBERS)
        || (*tag == Brace::num(layout::NEW_HEADER_REVISION)
            && items.get(layout::HEADER_MEMBERS..)
                == Some(layout::HEADER_SUFFIX.map(Brace::num).as_slice()))
}

pub(crate) fn header(node: &Brace) -> Result<Header> {
    let raw = list(node)?;
    let items = if raw.len() == 2 && raw[0].as_atom() == Some("0") && raw[1].as_list().is_some() {
        list(&raw[1])?
    } else {
        raw
    };
    let decoded = if header_layout(items)
        && items.first()
            == Some(&Brace::num(
                ibcmd_schema::metadata_record_upgrades::file_854::NEW_HEADER_REVISION,
            )) {
        // Measured 8.5.4 revision-4 header (`{4, ..., [0, 3]}`): strip the verified
        // default suffix and project through the canonical V3 header codec.
        let mut v3 =
            items[..ibcmd_schema::metadata_record_upgrades::file_854::HEADER_MEMBERS].to_vec();
        v3[0] = Brace::num(ibcmd_schema::metadata_record_upgrades::file_854::HEADER_REVISION);
        ibcmd_ir::md_header::MdObjectHeader::decode(&Brace::List(v3))?
    } else {
        ibcmd_ir::md_header::MdObjectHeader::decode(node)?
    };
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

/// `Name`, `Synonym`, `Comment` of an md header (unprefixed, as every object
/// and child object writes them).
pub(crate) fn header_elements(header: &Header) -> Result<[Element; 3]> {
    Ok([
        leaf("Name", header.name.clone()),
        localized_element("Synonym", &header.synonym)?,
        leaf("Comment", xml_text(&header.comment)),
    ])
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
#[derive(Debug)]
#[doc(hidden)]
pub enum UnsupportedDescriptorValue {
    Boolean(String),
    Enumeration(i64),
    NonNumericEnumeration(String),
}
impl std::fmt::Display for UnsupportedDescriptorValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Boolean(value) => write!(formatter, "expected 0/1, got {value}"),
            Self::Enumeration(code) => write!(formatter, "code {code} is not mapped"),
            Self::NonNumericEnumeration(value) => {
                write!(formatter, "expected an integer enum code, got {value}")
            }
        }
    }
}
impl std::error::Error for UnsupportedDescriptorValue {}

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

/// The full name of a referenced object; empty for the nil uuid.
pub(crate) fn reference_name(uuid: &str, names: &NameIndex) -> Result<String> {
    if is_nil(uuid) {
        return Ok(String::new());
    }
    if let Some(name) = names.name(uuid) {
        return Ok(name.to_string());
    }
    if names.raw_unresolved_refs() {
        return Ok(uuid.to_string());
    }
    Err(anyhow!("no name for uuid {uuid}"))
}
