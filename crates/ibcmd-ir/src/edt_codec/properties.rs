//! Compound values in EDT database-object descriptors. Unlike Designer XML,
//! collections are repeated siblings; there is no enclosing list element.
use super::{decode_edt_localized_entry, write_edt_typed_value};
use crate::ir::{
    CharacteristicIr, ChoiceParameterIr, ChoiceParameterLinkIr, LinkByTypeIr, LocalizedText,
    RefResolver, StandardAttributeIr, StandardSectionIr, TypedValueIr,
};
use crate::typed_value::{
    decode_choice_parameter_edt, decode_choice_parameter_link_edt, decode_link_by_type_edt,
    decode_typed_value_edt,
};
use crate::xml_codec::{XmlNode, escape_xml};
use anyhow::{Result, anyhow, bail};

fn leaf(out: &mut String, indent: &str, tag: &str, text: &str, eol: &str) {
    if !text.is_empty() {
        out.push_str(&format!("{indent}<{tag}>{}</{tag}>{eol}", escape_xml(text)));
    }
}

pub(super) fn write_link(out: &mut String, indent: &str, link: Option<&LinkByTypeIr>, eol: &str) {
    if let Some(link) = link {
        let inner = format!("{indent}  ");
        out.push_str(&format!("{indent}<linkByType>{eol}"));
        if link.link_item != "0" {
            leaf(out, &inner, "linkItem", &link.link_item, eol);
        }
        // An explicit empty field encodes the zero path. An absent field
        // would erase the link, including any non-default linkItem.
        if link.data_path.is_empty() {
            out.push_str(&format!("{inner}<field/>{eol}"));
        } else {
            leaf(out, &inner, "field", &link.data_path, eol);
        }
        out.push_str(&format!("{indent}</linkByType>{eol}"));
    }
}
pub(super) fn write_links(
    out: &mut String,
    indent: &str,
    links: &[ChoiceParameterLinkIr],
    eol: &str,
) {
    for link in links {
        let inner = format!("{indent}  ");
        out.push_str(&format!("{indent}<choiceParameterLinks>{eol}"));
        leaf(out, &inner, "name", &link.name, eol);
        if link.value_change != "Clear" {
            leaf(out, &inner, "changeMode", &link.value_change, eol);
        }
        leaf(out, &inner, "field", &link.data_path, eol);
        out.push_str(&format!("{indent}</choiceParameterLinks>{eol}"));
    }
}
pub(super) fn write_params(
    out: &mut String,
    indent: &str,
    params: &[ChoiceParameterIr],
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<()> {
    for p in params {
        let inner = format!("{indent}  ");
        out.push_str(&format!("{indent}<choiceParameters>{eol}"));
        leaf(out, &inner, "name", &p.name, eol);
        write_edt_typed_value(out, &inner, "value", &p.value, eol, resolver)?;
        out.push_str(&format!("{indent}</choiceParameters>{eol}"));
    }
    Ok(())
}
fn localized(out: &mut String, indent: &str, tag: &str, pairs: &LocalizedText, eol: &str) {
    for (key, value) in pairs {
        out.push_str(&format!("{indent}<{tag}>{eol}{indent}  <key>{}</key>{eol}{indent}  <value>{}</value>{eol}{indent}</{tag}>{eol}",escape_xml(key),escape_xml(value)));
    }
}

fn read_localized(n: &XmlNode, tag: &str) -> Result<LocalizedText> {
    n.children
        .iter()
        .filter(|c| c.local == tag)
        .map(decode_edt_localized_entry)
        .collect()
}

pub(super) fn write_section(
    out: &mut String,
    indent: &str,
    v: &StandardSectionIr,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<()> {
    out.push_str(&format!("{indent}<standardTabularSections>{eol}"));
    let inner = format!("{indent}  ");
    leaf(out, &inner, "name", &v.name, eol);
    localized(out, &inner, "synonym", &v.synonym, eol);
    leaf(out, &inner, "comment", &v.comment, eol);
    localized(out, &inner, "toolTip", &v.tool_tip, eol);
    if v.fill_checking != "DontCheck" {
        leaf(out, &inner, "fillChecking", &v.fill_checking, eol);
    }
    for attr in &v.attributes {
        write_standard(out, &inner, attr, eol, resolver)?;
    }
    out.push_str(&format!("{indent}</standardTabularSections>{eol}"));
    Ok(())
}
pub(super) fn read_section(n: &XmlNode, resolver: &dyn RefResolver) -> Result<StandardSectionIr> {
    Ok(StandardSectionIr {
        name: n
            .child_text("name")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("EDT standard tabular section needs name"))?
            .to_owned(),
        synonym: read_localized(n, "synonym")?,
        comment: n.child_text("comment").unwrap_or_default().to_owned(),
        tool_tip: read_localized(n, "toolTip")?,
        fill_checking: n
            .child_text("fillChecking")
            .unwrap_or("DontCheck")
            .to_owned(),
        attributes: n
            .children
            .iter()
            .filter(|c| c.local == "standardAttributes")
            .map(|c| read_standard(c, resolver))
            .collect::<Result<_>>()?,
    })
}

pub(super) fn write_standard(
    out: &mut String,
    indent: &str,
    v: &StandardAttributeIr,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<()> {
    out.push_str(&format!("{indent}<standardAttributes>{eol}"));
    let inner = format!("{indent}  ");
    let i = inner.as_str();
    if v.data_history != "DontUse" {
        leaf(out, i, "dataHistory", &v.data_history, eol);
    }
    leaf(out, i, "name", &v.name, eol);
    localized(out, i, "synonym", &v.synonym, eol);
    leaf(out, i, "comment", &v.comment, eol);
    localized(out, i, "toolTip", &v.tool_tip, eol);
    if v.fill_from_filling_value {
        leaf(out, i, "fillFromFillingValue", "true", eol);
    }
    write_edt_typed_value(out, i, "fillValue", &v.fill_value, eol, resolver)?;
    if v.fill_checking != "DontCheck" {
        leaf(out, i, "fillChecking", &v.fill_checking, eol);
    }
    write_links(out, i, &v.choice_parameter_links, eol);
    write_params(out, i, &v.choice_parameters, eol, resolver)?;
    if v.full_text_search != "Use" {
        leaf(out, i, "fullTextSearch", &v.full_text_search, eol);
    }
    localized(out, i, "format", &v.format, eol);
    localized(out, i, "editFormat", &v.edit_format, eol);
    leaf(out, i, "mask", &v.mask, eol);
    for (tag, flag) in [
        ("multiLine", v.multi_line),
        ("extendedEdit", v.extended_edit),
        ("passwordMode", v.password_mode),
        ("markNegatives", v.mark_negatives),
    ] {
        if flag {
            leaf(out, i, tag, "true", eol);
        }
    }
    write_edt_typed_value(out, i, "minValue", &v.min_value, eol, resolver)?;
    write_edt_typed_value(out, i, "maxValue", &v.max_value, eol, resolver)?;
    leaf(out, i, "choiceForm", &v.choice_form, eol);
    for (tag, value) in [
        ("createOnInput", &v.create_on_input),
        ("quickChoice", &v.quick_choice),
        ("choiceHistoryOnInput", &v.choice_history_on_input),
    ] {
        if value != "Auto" {
            leaf(out, i, tag, value, eol);
        }
    }
    if let Some(value) = &v.type_reduction_mode {
        leaf(out, i, "typeReductionMode", value, eol);
    }
    write_link(out, i, v.link_by_type.as_ref(), eol);
    out.push_str(&format!("{indent}</standardAttributes>{eol}"));
    Ok(())
}
pub(super) fn read_standard(
    n: &XmlNode,
    resolver: &dyn RefResolver,
) -> Result<StandardAttributeIr> {
    let text = |tag: &str, default: &str| n.child_text(tag).unwrap_or(default).to_owned();
    let typed = |tag: &str| {
        n.child(tag)
            .map(|v| decode_typed_value_edt(v, resolver))
            .transpose()
            .map(Option::unwrap_or_default)
    };
    let boolean = |tag: &str| match n.child_text(tag) {
        Some("true") => Ok(true),
        None | Some("false") => Ok(false),
        Some(v) => bail!("invalid standard attribute {tag}: {v}"),
    };
    Ok(StandardAttributeIr {
        name: n
            .child_text("name")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| anyhow!("EDT standard attribute needs name"))?
            .to_owned(),
        link_by_type: n
            .child("linkByType")
            .map(decode_link_by_type_edt)
            .transpose()?
            .flatten(),
        fill_checking: text("fillChecking", "DontCheck"),
        multi_line: boolean("multiLine")?,
        fill_from_filling_value: boolean("fillFromFillingValue")?,
        create_on_input: text("createOnInput", "Auto"),
        type_reduction_mode: n.child_text("typeReductionMode").map(str::to_owned),
        max_value: typed("maxValue")?,
        tool_tip: read_localized(n, "toolTip")?,
        extended_edit: boolean("extendedEdit")?,
        format: read_localized(n, "format")?,
        choice_form: text("choiceForm", ""),
        quick_choice: text("quickChoice", "Auto"),
        choice_history_on_input: text("choiceHistoryOnInput", "Auto"),
        edit_format: read_localized(n, "editFormat")?,
        password_mode: boolean("passwordMode")?,
        data_history: text("dataHistory", "DontUse"),
        mark_negatives: boolean("markNegatives")?,
        min_value: typed("minValue")?,
        synonym: read_localized(n, "synonym")?,
        comment: text("comment", ""),
        full_text_search: text("fullTextSearch", "Use"),
        choice_parameter_links: n
            .children
            .iter()
            .filter(|c| c.local == "choiceParameterLinks")
            .map(decode_choice_parameter_link_edt)
            .collect::<Result<_>>()?,
        fill_value: typed("fillValue")?,
        mask: text("mask", ""),
        choice_parameters: n
            .children
            .iter()
            .filter(|c| c.local == "choiceParameters")
            .map(|c| decode_choice_parameter_edt(c, resolver))
            .collect::<Result<_>>()?,
    })
}

pub(super) fn write_characteristic(
    out: &mut String,
    indent: &str,
    c: &CharacteristicIr,
    eol: &str,
    resolver: &dyn RefResolver,
) -> Result<()> {
    out.push_str(&format!("{indent}<characteristics>{eol}"));
    let i = format!("{indent}  ");
    leaf(out, &i, "characteristicTypes", &c.types_from, eol);
    leaf(out, &i, "keyField", &c.key_field, eol);
    leaf(out, &i, "typesFilterField", &c.types_filter_field, eol);
    write_edt_typed_value(
        out,
        &i,
        "typesFilterValue",
        &c.types_filter_value,
        eol,
        resolver,
    )?;
    for (tag, v) in [
        ("dataPathField", &c.data_path_field),
        ("multipleValuesUseField", &c.multiple_values_use_field),
        ("characteristicValues", &c.values_from),
        ("objectField", &c.object_field),
        ("typeField", &c.type_field),
        ("valueField", &c.value_field),
        ("multipleValuesKeyField", &c.multiple_values_key_field),
        ("multipleValuesOrderField", &c.multiple_values_order_field),
    ] {
        leaf(out, &i, tag, v, eol);
    }
    out.push_str(&format!("{indent}</characteristics>{eol}"));
    Ok(())
}
pub(super) fn read_characteristic(
    n: &XmlNode,
    resolver: &dyn RefResolver,
) -> Result<CharacteristicIr> {
    let field = |tag: &str| n.child_text(tag).unwrap_or("-1").to_owned();
    Ok(CharacteristicIr {
        types_from: n
            .child_text("characteristicTypes")
            .unwrap_or_default()
            .to_owned(),
        key_field: field("keyField"),
        types_filter_field: field("typesFilterField"),
        types_filter_value: n
            .child("typesFilterValue")
            .map(|v| decode_typed_value_edt(v, resolver))
            .transpose()?
            .unwrap_or(TypedValueIr::Undefined),
        data_path_field: field("dataPathField"),
        multiple_values_use_field: field("multipleValuesUseField"),
        values_from: n
            .child_text("characteristicValues")
            .unwrap_or_default()
            .to_owned(),
        object_field: field("objectField"),
        type_field: field("typeField"),
        value_field: field("valueField"),
        multiple_values_key_field: field("multipleValuesKeyField"),
        multiple_values_order_field: field("multipleValuesOrderField"),
    })
}
