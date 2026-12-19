//! Row decoders every family shares in the export direction: the md header,
//! localized strings, type descriptions, typed values, design-time and
//! metadata references, data paths, the attribute body with its choice
//! parameters and links, standard attributes. Each is the inverse of a load
//! direction encoder (`md_base`, `localized`, `types.rs`, `attribute.rs`, the
//! standard-attribute bag of `objects_parts.rs`) and writes XML elements.

use anyhow::{Result, anyhow, bail};

use super::super::brace::Brace;
use super::{
    Build, ExportContext, NameIndex, atom, el, is_nil, item, leaf, list, number, short, string,
    xml_text,
};
use crate::metadata_model::xml::Element;

// The inverse of `types.rs` and `attribute.rs` lives next to their forward
// tables (`types_export.rs`, `attribute_export.rs`): one owner per table
// pair. Re-exported here for the decoders that call them.
#[allow(unused_imports)]
pub(crate) use crate::metadata_model::attribute::export::{
    ATTRIBUTE_BODY_PROPERTIES, AttributeElements, attribute_elements, attribute_header,
    attribute_properties, choice_parameter_links_element, choice_parameters_element,
    link_by_type_element, typed_header_elements,
};
#[allow(unused_imports)]
pub(crate) use crate::metadata_model::attribute::{
    CHOICE_FOLDERS_AND_ITEMS, CHOICE_HISTORY_ON_INPUT, CREATE_ON_INPUT, FILL_CHECKING, QUICK_CHOICE,
};
#[allow(unused_imports)]
pub(crate) use crate::metadata_model::types::export::{
    data_path_text, design_time_ref_text, field_text, metadata_ref_text, standard_attribute_name,
    type_children, type_element, value_element,
};
#[allow(unused_imports)]
pub(crate) use crate::metadata_model::types::standard_attribute_codes;

/// The object a row belongs to: data paths and standard attributes are
/// spelled relative to it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Owner<'a> {
    pub kind: &'a str,
    /// `Catalog.X`
    pub full_name: &'a str,
}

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
#[derive(Clone, Debug)]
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

// ---------------------------------------------------------------------------
// Standard attributes.

const STANDARD_ATTRIBUTE_CLASS: &str = "510405d3-2a0c-4fea-960a-7fee59b32f9b";

/// `{1,<n>,{<code>},<class>,<bag>...}` -> the `xr:StandardAttribute`
/// elements, named through the family's codes.
pub(crate) fn standard_attribute_elements(
    body: &Brace,
    codes: &[(&'static str, i64)],
    owner: Owner<'_>,
    context: &ExportContext,
) -> Result<Vec<Element>> {
    let fields = list(body)?;
    if atom(item(fields, 0)?)? != "1" {
        bail!("not a standard attribute block: {}", short(body));
    }
    let count = number(item(fields, 1)?)? as usize;
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let marker = list(item(fields, 2 + 3 * index)?)?;
        let code = number(item(marker, 0)?)?;
        if atom(item(fields, 3 + 3 * index)?)? != STANDARD_ATTRIBUTE_CLASS {
            bail!("unexpected standard attribute class");
        }
        let name = codes
            .iter()
            .find_map(|(name, value)| (*value == code).then_some(*name))
            .ok_or_else(|| anyhow!("no standard attribute {code} for {}", owner.kind))?;
        let bag = item(fields, 4 + 3 * index)?;
        out.push(standard_attribute(name, bag, owner, context)?);
    }
    Ok(out)
}

/// `{0}` -> none; `{1,<body>}` -> `<StandardAttributes>`.
pub(crate) fn standard_attributes_element(
    qname: &str,
    node: &Brace,
    codes: &[(&'static str, i64)],
    owner: Owner<'_>,
    context: &ExportContext,
) -> Result<Option<Element>> {
    let fields = list(node)?;
    match fields {
        [flag] if atom(flag)? == "0" => Ok(None),
        [flag, body] if atom(flag)? == "1" => Ok(Some(
            el(qname).children(standard_attribute_elements(body, codes, owner, context)?),
        )),
        _ => bail!("bad standard attributes {}", short(node)),
    }
}

/// The bag of one standard attribute -> `<xr:StandardAttribute name=..>`
/// with its 25 properties in XML order.
fn standard_attribute(
    name: &str,
    bag: &Brace,
    owner: Owner<'_>,
    context: &ExportContext,
) -> Result<Element> {
    let names = &context.names;
    let fields = list(bag)?;
    let declared = number(item(fields, 1)?)? as usize;
    if fields.len() != 2 + 2 * declared {
        bail!("bad standard attribute bag {}", short(bag));
    }
    let mut values = std::collections::HashMap::with_capacity(declared);
    for pair in fields[2..].chunks(2) {
        values.insert(atom(&pair[0])?, &pair[1]);
    }
    let get = |key: &str| -> Result<&Brace> {
        values
            .get(key)
            .copied()
            .ok_or_else(|| anyhow!("standard attribute {name} has no {key}"))
    };
    // `{"#",<type>,<payload>}` -> payload.
    let payload = |key: &str| -> Result<&Brace> { item(list(get(key)?)?, 2) };
    // `{"#",<type>,{<type>,<code>}}` -> code.
    let nested = |key: &str| -> Result<&Brace> { item(list(payload(key)?)?, 1) };
    let flag = |key: &str| -> Result<&'static str> { bool_text(item(list(get(key)?)?, 1)?) };
    let text = |key: &str| -> Result<String> { Ok(xml_text(string(item(list(get(key)?)?, 1)?)?)) };

    use ibcmd_format_schema::standard_attribute_bag as bag;

    let choice_form = {
        let reference = list(payload(bag::KEY_CHOICE_FORM)?)?;
        reference_name(atom(item(reference, 1)?)?, names)?
    };
    let type_reduction = match values.get(bag::KEY_TYPE_REDUCTION_MODE) {
        // Rows before 8.3.27 do not store it: a catalog's owner denies, every
        // other standard attribute transforms.
        None if name == "Owner" => "Deny",
        None => "TransformValues",
        Some(_) => match number(nested(bag::KEY_TYPE_REDUCTION_MODE)?)? {
            0 => "TransformValues",
            2 => "Deny",
            other => bail!("unknown TypeReductionMode {other}"),
        },
    };
    Ok(el("xr:StandardAttribute")
        .attr("name", name)
        .child(link_by_type_element(
            "xr:LinkByType",
            payload(bag::KEY_LINK_BY_TYPE)?,
            owner,
            names,
        )?)
        .child(leaf(
            "xr:FillChecking",
            code_text(payload(bag::KEY_FILL_CHECKING)?, FILL_CHECKING)?,
        ))
        .child(leaf("xr:MultiLine", flag(bag::KEY_MULTI_LINE)?))
        .child(leaf(
            "xr:FillFromFillingValue",
            flag(bag::KEY_FILL_FROM_FILLING_VALUE)?,
        ))
        .child(leaf(
            "xr:CreateOnInput",
            code_text(nested(bag::KEY_CREATE_ON_INPUT)?, CREATE_ON_INPUT)?,
        ))
        .child(leaf("xr:TypeReductionMode", type_reduction))
        .child(value_element(
            "xr:MaxValue",
            get(bag::KEY_MAX_VALUE)?,
            names,
        )?)
        .child(localized_element(
            "xr:ToolTip",
            payload(bag::KEY_TOOL_TIP)?,
        )?)
        .child(leaf("xr:ExtendedEdit", flag(bag::KEY_EXTENDED_EDIT)?))
        .child(localized_element("xr:Format", payload(bag::KEY_FORMAT)?)?)
        .child(leaf("xr:ChoiceForm", choice_form))
        .child(leaf(
            "xr:QuickChoice",
            code_text(nested(bag::KEY_QUICK_CHOICE)?, QUICK_CHOICE)?,
        ))
        .child(leaf(
            "xr:ChoiceHistoryOnInput",
            code_text(
                payload(bag::KEY_CHOICE_HISTORY_ON_INPUT)?,
                CHOICE_HISTORY_ON_INPUT,
            )?,
        ))
        .child(localized_element(
            "xr:EditFormat",
            payload(bag::KEY_EDIT_FORMAT)?,
        )?)
        .child(leaf("xr:PasswordMode", flag(bag::KEY_PASSWORD_MODE)?))
        .child(leaf(
            "xr:DataHistory",
            code_text(
                nested(bag::KEY_DATA_HISTORY)?,
                &[("DontUse", 0), ("Use", 1)],
            )?,
        ))
        .child(leaf("xr:MarkNegatives", flag(bag::KEY_MARK_NEGATIVES)?))
        .child(value_element(
            "xr:MinValue",
            get(bag::KEY_MIN_VALUE)?,
            names,
        )?)
        .child(localized_element("xr:Synonym", payload(bag::KEY_SYNONYM)?)?)
        .child(leaf("xr:Comment", text(bag::KEY_COMMENT)?))
        .child(leaf(
            "xr:FullTextSearch",
            code_text(
                nested(bag::KEY_FULL_TEXT_SEARCH)?,
                &[("DontUse", 0), ("Use", 1)],
            )?,
        ))
        .child(choice_parameter_links_element(
            "xr:ChoiceParameterLinks",
            payload(bag::KEY_CHOICE_PARAMETER_LINKS)?,
            owner,
            names,
        )?)
        .child(value_element(
            "xr:FillValue",
            get(bag::KEY_FILL_VALUE)?,
            names,
        )?)
        .child(leaf("xr:Mask", text(bag::KEY_MASK)?))
        .child(choice_parameters_element(
            "xr:ChoiceParameters",
            payload(bag::KEY_CHOICE_PARAMETERS)?,
            names,
        )?))
}

// ---------------------------------------------------------------------------
// Procedures.

/// A procedure (`<module uuid>`, `"method"`) -> `CommonModule.X.method`;
/// empty for the nil module and an empty name.
pub(crate) fn handler_text(module: &Brace, method: &Brace, names: &NameIndex) -> Result<String> {
    let module = atom(module)?;
    let method = string(method)?;
    if is_nil(module) && method.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("{}.{method}", reference_name(module, names)?))
}
