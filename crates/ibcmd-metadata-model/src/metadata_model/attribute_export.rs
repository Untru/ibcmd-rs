//! The export direction of `attribute.rs`: the `{27,...}` attribute body with
//! its choice parameters, links and link by type -> the XML properties, in
//! an owner's order or by name. It reads the forward code tables of
//! `attribute.rs`; `export::values` re-exports it.

use anyhow::{Result, anyhow, bail};

use super::{
    CHOICE_FOLDERS_AND_ITEMS, CHOICE_HISTORY_ON_INPUT, CREATE_ON_INPUT, FILL_CHECKING, QUICK_CHOICE,
};
use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::values::{
    Header, Owner, bool_text, code_text, header, header_elements, localized_element, reference_name,
};
use crate::metadata_model::export::{
    Build, ExportContext, NameIndex, atom, el, item, leaf, list, number, short, string, xml_text,
};
use crate::metadata_model::types::export::{
    data_path_text, fill_value_element, type_element, value_element,
};
use crate::metadata_model::xml::Element;

/// Private native-comparison projection, not an edit to the staged body.
/// Only the exactly framed dormant empty string of a known nonstring
/// domain with filling disabled has the measured nil XML projection.
pub(crate) fn project_native_fill_value(body: &mut Brace, names: &NameIndex) -> Result<()> {
    use crate::metadata_model::types::{empty_string_value, undefined};
    use ibcmd_schema::metadata_attribute_body as layout;
    let fields = body
        .as_list_mut()
        .ok_or_else(|| anyhow!("not an attribute body"))?;
    if fields.len() != layout::FIELD_COUNT || fields.first() != Some(&Brace::num(layout::VERSION)) {
        bail!("not a supported attribute body");
    }
    let [version, _, pattern] = list(&fields[layout::TYPED_HEADER_SLOT])? else {
        bail!("not a typed attribute header");
    };
    if version != &Brace::num(layout::TYPED_HEADER_VERSION) {
        bail!("not a supported typed attribute header");
    }
    let fill = &fields[layout::FILL_VALUE_SLOT];
    if *fill == empty_string_value() && fill_value_element(fill, pattern, names)?.is_nil() {
        if fields[layout::FILL_FROM_FILLING_VALUE_SLOT] != Brace::flag(false) {
            bail!("unmeasured active nonstring FillValue");
        }
        fields[layout::FILL_VALUE_SLOT] = undefined();
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Choice parameters, links, link by type.

/// `{3,<n>,<segment>...,<link item>}` -> `<qname>` (self-closed when empty).
pub(crate) fn link_by_type_element(
    qname: &str,
    node: &Brace,
    owner: Owner<'_>,
    names: &NameIndex,
) -> Result<Element> {
    let fields = list(node)?;
    let count = number(item(fields, 1)?)? as usize;
    if count == 0 {
        return Ok(el(qname));
    }
    let segments = fields
        .get(2..2 + count)
        .ok_or_else(|| anyhow!("short link by type {}", short(node)))?;
    let link_item = atom(item(fields, 2 + count)?)?;
    Ok(el(qname)
        .child(leaf("xr:DataPath", data_path_text(segments, owner, names)?))
        .child(leaf("xr:LinkItem", link_item)))
}

/// `{5006,<n>,"name",<segments>,<segment>...,<0|1>...}` -> `<qname>`.
pub(crate) fn choice_parameter_links_element(
    qname: &str,
    node: &Brace,
    owner: Owner<'_>,
    names: &NameIndex,
) -> Result<Element> {
    let fields = list(node)?;
    let count = number(item(fields, 1)?)? as usize;
    let mut element = el(qname);
    let mut position = 2;
    for _ in 0..count {
        let name = string(item(fields, position)?)?;
        let segment_count = number(item(fields, position + 1)?)? as usize;
        let segments = fields
            .get(position + 2..position + 2 + segment_count)
            .ok_or_else(|| anyhow!("short choice parameter link {}", short(node)))?;
        let change = match atom(item(fields, position + 2 + segment_count)?)? {
            "0" => "Clear",
            "1" => "DontChange",
            other => bail!("unknown ValueChange {other}"),
        };
        element.children.push(
            el("xr:Link")
                .child(leaf("xr:Name", name))
                .child(
                    leaf("xr:DataPath", data_path_text(segments, owner, names)?)
                        .attr("type", "xs:string"),
                )
                .child(leaf("xr:ValueChange", change)),
        );
        position += 3 + segment_count;
    }
    Ok(element)
}

/// `{0,<n>,"name",<value>...}` -> `<qname><app:item name=..><app:value/>`.
pub(crate) fn choice_parameters_element(
    qname: &str,
    node: &Brace,
    names: &NameIndex,
) -> Result<Element> {
    let fields = list(node)?;
    let count = number(item(fields, 1)?)? as usize;
    let mut element = el(qname);
    for index in 0..count {
        let name = string(item(fields, 2 + 2 * index)?)?;
        let value = item(fields, 3 + 2 * index)?;
        element
            .children
            .push(el("app:item").attr("name", name).child(value_element(
                "app:value",
                value,
                names,
            )?));
    }
    Ok(element)
}

// ---------------------------------------------------------------------------
// The attribute body.

/// The uuid of an attribute body `{27,{2,<md base>,<pattern>},...}`.
pub(crate) fn attribute_header(body: &Brace) -> Result<Header> {
    let slots = list(body)?;
    if atom(item(slots, 0)?)? != "27" {
        bail!("not an attribute body: {}", short(body));
    }
    let typed = list(item(slots, 1)?)?;
    header(item(typed, 1)?)
}

/// The `<Properties>` children of an attribute body, in XML order: the
/// header, `Type`, the body's properties (`FillFromFillingValue` and
/// `FillValue` only when `with_fill`), then the owner's own `tail`.
pub(crate) fn attribute_properties(
    body: &Brace,
    with_fill: bool,
    tail: Vec<Element>,
    owner: Owner<'_>,
    context: &ExportContext,
) -> Result<Element> {
    let names = &context.names;
    let slots = list(body)?;
    if atom(item(slots, 0)?)? != "27" || slots.len() != 23 {
        bail!("not an attribute body: {}", short(body));
    }
    let typed = list(item(slots, 1)?)?;
    let head = header(item(typed, 1)?)?;
    let [name, synonym, comment] = header_elements(&head)?;
    let pattern = item(typed, 2)?;
    let mut properties = el("Properties")
        .child(name)
        .child(synonym)
        .child(comment)
        .child(type_element("Type", pattern, names)?)
        .child(leaf("PasswordMode", bool_text(&slots[2])?))
        .child(localized_element("Format", &slots[3])?)
        .child(localized_element("EditFormat", &slots[18])?)
        .child(localized_element("ToolTip", &slots[4])?)
        .child(leaf("MarkNegatives", bool_text(&slots[5])?))
        .child(leaf("Mask", xml_text(string(&slots[6])?)))
        .child(leaf("MultiLine", bool_text(&slots[7])?))
        .child(leaf("ExtendedEdit", bool_text(&slots[17])?))
        .child(value_element("MinValue", &slots[8], names)?)
        .child(value_element("MaxValue", &slots[9], names)?);
    if with_fill {
        properties = properties
            .child(leaf("FillFromFillingValue", bool_text(&slots[20])?))
            .child(fill_value_element(&slots[19], pattern, names)?);
    }
    properties = properties
        .child(leaf("FillChecking", code_text(&slots[13], FILL_CHECKING)?))
        .child(leaf(
            "ChoiceFoldersAndItems",
            code_text(&slots[10], CHOICE_FOLDERS_AND_ITEMS)?,
        ))
        .child(choice_parameter_links_element(
            "ChoiceParameterLinks",
            &slots[14],
            owner,
            names,
        )?)
        .child(choice_parameters_element(
            "ChoiceParameters",
            &slots[16],
            names,
        )?)
        .child(leaf("QuickChoice", code_text(&slots[12], QUICK_CHOICE)?))
        .child(leaf(
            "CreateOnInput",
            code_text(&slots[21], CREATE_ON_INPUT)?,
        ))
        .child(leaf(
            "ChoiceForm",
            reference_name(atom(&slots[11])?, names)?,
        ))
        .child(link_by_type_element(
            "LinkByType",
            &slots[15],
            owner,
            names,
        )?)
        .child(leaf(
            "ChoiceHistoryOnInput",
            code_text(&slots[22], CHOICE_HISTORY_ON_INPUT)?,
        ));
    Ok(properties.children(tail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata_model::attribute::attribute_body;
    use crate::metadata_model::objects::parts::Compat;
    use crate::metadata_model::types::tests::{context, element};

    #[test]
    fn empty_string_fill_value_follows_the_declared_type_in_both_attribute_readers() {
        let source = context();
        let context = ExportContext {
            names: NameIndex::from_config_index(&source.index),
            version: "2.20".to_string(),
            compat: Compat(8, 3, 27),
        };
        let owner = Owner {
            kind: "Catalog",
            full_name: "Catalog.Test",
        };
        for (types, nil) in [
            ("<v8:Type>xs:decimal</v8:Type>", true),
            ("<v8:Type>xs:boolean</v8:Type>", true),
            ("<v8:Type>xs:dateTime</v8:Type>", true),
            ("<v8:Type>cfg:CatalogRef.Валюты</v8:Type>", true),
            ("<v8:Type>xs:string</v8:Type>", false),
            (
                "<v8:Type>xs:decimal</v8:Type><v8:Type>xs:string</v8:Type>",
                false,
            ),
            ("", false),
        ] {
            let properties = element(&format!(
                "<Properties><Name>Test</Name><Type>{types}</Type><FillValue xsi:type=\"xs:string\"/></Properties>"
            ));
            let body = attribute_body("a3ac4b22-1387-4c02-b605-2ff9b5776314", &properties, &source)
                .unwrap();
            assert_eq!(
                body.at(&[19]),
                Some(&ibcmd_restructure::brace_list![
                    Brace::str("S"),
                    Brace::str("")
                ])
            );
            let direct = attribute_properties(&body, true, Vec::new(), owner, &context).unwrap();
            let fill = Element::child(&direct, "FillValue").unwrap();
            assert_eq!(Element::attr(fill, "nil"), nil.then_some("true"), "{types}");
            assert_eq!(
                Element::attr(fill, "type"),
                (!nil).then_some("xs:string"),
                "{types}"
            );
        }
    }
}
