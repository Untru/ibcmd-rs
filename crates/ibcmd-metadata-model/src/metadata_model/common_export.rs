//! The export direction for the common objects and services: a stored row
//! -> the object's XML DOM, and what the row contributes to a name index.
//!
//! CommonModule, CommonPicture, CommonTemplate, CommonCommand, CommandGroup,
//! Role, XDTOPackage, StyleItem, Style, PaletteColor (8.5), WebService,
//! HTTPService, WSReference, IntegrationService, Bot. Each decoder walks the
//! layout of `common.rs` backwards and reads its code tables (a child module
//! sees the private ones); colours and fonts invert the form body encoder's
//! tables (`form_native`), which the load direction writes them with.

use anyhow::{Result, anyhow, bail};

use super::{BORDER_TYPE, COLOR_TYPE, FONT_TYPE, TEMPLATE_TYPES};
use crate::metadata_model::brace::Brace;
use crate::metadata_model::export::values::{
    Header, bool_text, code_text, header, header_elements,
};
use crate::metadata_model::export::{
    Build, ExportContext, NameIndex, ObjectNames, atom, el, item, leaf, list, number, short,
    string, xml_text,
};
use crate::metadata_model::xml::Element;
use ibcmd_1c_vocab::{border, palette, spellings};

/// Decodes one stored row of a common kind into the object's element.
pub(crate) fn decode(kind: &str, row: &Brace, context: &ExportContext) -> Result<Element> {
    if kind == "Interface" {
        return crate::metadata_model::interface::Interface::from_brace(row)?.to_xml();
    }
    if kind == "ExternalDataSource" {
        return crate::metadata_model::external_data_source::decode(row, &context.names);
    }
    if let Some(codec) = crate::metadata_model::ir_codec::for_kind(kind) {
        return crate::metadata_model::ir_codec::export_element(codec, row, context);
    }
    let root = list(row)?;
    if atom(item(root, 0)?)? != "1" {
        bail!("not a descriptor row: {}", short(row));
    }
    let payload = item(root, 1)?;
    let names = &context.names;
    match kind {
        "CommonPicture" => common_picture(payload),
        "CommonTemplate" => common_template(payload),
        "Role" => header_only("Role", payload, "6"),
        "Style" => header_only("Style", payload, "3"),
        "PaletteColor" => palette_color(payload, names),
        "StyleItem" => style_item(payload, names),
        other => bail!("{other} is not a common kind"),
    }
}

/// The payload's fields, its version checked.
fn record<'a>(payload: &'a Brace, version: &str, kind: &str) -> Result<&'a [Brace]> {
    let fields = list(payload)?;
    if atom(item(fields, 0)?)? != version {
        bail!("not a {kind} record: {}", short(payload));
    }
    Ok(fields)
}

/// `<Properties>` with the header's `Name`, `Synonym`, `Comment`.
fn header_properties(head: &Header) -> Result<Element> {
    let [name, synonym, comment] = header_elements(head)?;
    Ok(el("Properties").child(name).child(synonym).child(comment))
}

fn object(kind: &str, uuid: &str) -> Element {
    el(kind).attr("uuid", uuid)
}

fn flag(name: &str, node: &Brace) -> Result<Element> {
    Ok(leaf(name, bool_text(node)?))
}

fn coded(name: &str, node: &Brace, table: &[(&'static str, i64)]) -> Result<Element> {
    Ok(leaf(name, code_text(node, table)?))
}

// ---------------------------------------------------------------------------
// Simple records.

/// `{4,<header>,choice,appearance}`
fn common_picture(payload: &Brace) -> Result<Element> {
    let fields = record(payload, "4", "CommonPicture")?;
    let head = header(item(fields, 1)?)?;
    let properties = header_properties(&head)?
        .child(flag("AvailabilityForChoice", item(fields, 2)?)?)
        .child(flag("AvailabilityForAppearance", item(fields, 3)?)?);
    Ok(object("CommonPicture", &head.uuid).child(properties))
}

/// `{4,<header>,type}`
fn common_template(payload: &Brace) -> Result<Element> {
    let fields = match list(payload)? {
        fields @ [tag, _, _, suffix]
            if *tag == Brace::num(ibcmd_schema::metadata_record_upgrades::file_854::TEMPLATE.2)
                && *suffix
                    == Brace::num(
                        ibcmd_schema::metadata_record_upgrades::file_854::WRAPPER_SUFFIX,
                    ) =>
        {
            fields
        }
        _ => record(payload, "4", "CommonTemplate")?,
    };
    let head = header(item(fields, 1)?)?;
    let properties =
        header_properties(&head)?.child(coded("TemplateType", item(fields, 2)?, TEMPLATE_TYPES)?);
    Ok(object("CommonTemplate", &head.uuid).child(properties))
}

/// A role `{6,<header>,1,0,0}`, a style `{3,<header>}`: the header alone.
fn header_only(kind: &str, payload: &Brace, version: &str) -> Result<Element> {
    let fields = record(payload, version, kind)?;
    let head = header(item(fields, 1)?)?;
    Ok(object(kind, &head.uuid).child(header_properties(&head)?))
}

// ---------------------------------------------------------------------------
// Colours, fonts, borders.

/// A colour tuple (`{3,<space>,{..}}`, 8.5 `{4,<space>,{..},<kind>}`) -> its
/// XML spelling: the inverse of `form_native::format_native_color`.
fn color_text(node: &Brace, names: &NameIndex) -> Result<String> {
    let fields = list(node)?;
    let space = atom(item(fields, 1)?)?;
    let value = list(item(fields, 2)?)?;
    let (version, kind) = (
        atom(item(fields, 0)?)?,
        fields.get(3).map(atom).transpose()?,
    );
    let named = |name: Option<String>| -> Result<String> {
        name.ok_or_else(|| anyhow!("unknown colour {}", short(node)))
    };
    let numeric = |node: &Brace| -> Result<i32> {
        atom(node)?
            .parse()
            .map_err(|_| anyhow!("unknown colour {}", short(node)))
    };
    if version == "4" && kind == Some("5") {
        let index = u8::try_from(number(item(value, 0)?)?).ok();
        let name = index
            .and_then(palette::by_index)
            .ok_or_else(|| anyhow!("unknown palette colour {}", short(node)))?;
        return Ok(format!("pal:{name}"));
    }
    if !(version == "3" || (version == "4" && kind == Some(space))) {
        bail!("unsupported colour {}", short(node));
    }
    Ok(match (space, value) {
        ("4", [code]) if atom(code)? == "-1" => "auto".to_string(),
        ("0", [code]) => {
            let bgr = number(code)?;
            format!(
                "#{:02X}{:02X}{:02X}",
                bgr & 0xff,
                (bgr >> 8) & 0xff,
                (bgr >> 16) & 0xff
            )
        }
        ("1", [_]) => named(spellings::win(numeric(item(value, 0)?)?))?,
        ("2", [_]) => named(spellings::web(numeric(item(value, 0)?)?))?,
        ("3", [_]) => named(spellings::style_color(numeric(item(value, 0)?)?))?,
        ("3", [zero, uuid]) if atom(zero)? == "0" => {
            format!("style:{}", style_item_name(atom(uuid)?, names)?)
        }
        _ => bail!("unsupported colour {}", short(node)),
    })
}

/// A style item's name by uuid (`StyleItem.X` -> `X`).
fn style_item_name(uuid: &str, names: &NameIndex) -> Result<String> {
    let full = names
        .name(uuid)
        .ok_or_else(|| anyhow!("no name for style item {uuid}"))?;
    full.strip_prefix("StyleItem.")
        .map(str::to_string)
        .ok_or_else(|| anyhow!("{full} is not a style item"))
}

/// A font tuple (`{7,...}`, 8.5 `{8,...}`) -> the `<Value>` attributes in the
/// order the platform writes them: the inverse of
/// `form_native::format_native_font`.
fn font_attributes(node: &Brace, names: &NameIndex) -> Result<Vec<(&'static str, String)>> {
    let fields = list(node)?;
    if !matches!(atom(item(fields, 0)?)?, "7" | "8") {
        bail!("not a font: {}", short(node));
    }
    let kind = atom(item(fields, 1)?)?;
    let flag = |node: &Brace| -> Result<String> { Ok(bool_text(node)?.to_string()) };
    let height = |node: &Brace| -> Result<String> {
        let tenths = number(node)?;
        if tenths % 10 != 0 {
            bail!("font height {tenths} is not whole points");
        }
        Ok((tenths / 10).to_string())
    };
    let bold = |node: &Brace| -> Result<String> {
        Ok(match atom(node)? {
            "700" => "true",
            "400" => "false",
            other => bail!("unknown font weight {other}"),
        }
        .to_string())
    };
    if kind == "0" {
        // `{7,0,575,height,0,0,0,weight,italic,underline,strikeout,0,0,0,0,0,
        // "face",1,scale}`, 8.5 appending `0`.
        if atom(item(fields, 2)?)? != "575" {
            bail!("unsupported absolute font {}", short(node));
        }
        return Ok(vec![
            ("faceName", xml_text(string(item(fields, 16)?)?)),
            ("height", height(item(fields, 3)?)?),
            ("bold", bold(item(fields, 7)?)?),
            ("italic", flag(item(fields, 8)?)?),
            ("underline", flag(item(fields, 9)?)?),
            ("strikeout", flag(item(fields, 10)?)?),
            ("kind", "Absolute".to_string()),
            ("scale", atom(item(fields, 18)?)?.to_string()),
        ]);
    }
    let mask = number(item(fields, 2)?)?;
    let mut position = 3;
    let mut out = Vec::new();
    let kind_text = match kind {
        "1" | "2" => {
            let slot = list(item(fields, position)?)?;
            position += 1;
            let reference = match (kind, slot) {
                ("1", [code]) => match atom(code)? {
                    "0" => "sys:DefaultGUIFont".to_string(),
                    "2" => "sys:ANSIFixedFont".to_string(),
                    other => bail!("unknown Windows font {other}"),
                },
                ("2", [code]) => {
                    let code: i32 = atom(code)?
                        .parse()
                        .map_err(|_| anyhow!("unknown style font {}", short(node)))?;
                    spellings::style_font(code)
                        .ok_or_else(|| anyhow!("unknown style font {code}"))?
                }
                ("2", [zero, uuid]) if atom(zero)? == "0" => {
                    format!("style:{}", style_item_name(atom(uuid)?, names)?)
                }
                _ => bail!("unsupported font reference {}", short(node)),
            };
            out.push(("ref", reference));
            if kind == "1" {
                "WindowsFont"
            } else {
                "StyleItem"
            }
        }
        "3" => "AutoFont",
        other => bail!("unknown font kind {other}"),
    };
    // The values follow the mask: height, weight, italic, underline,
    // strikeout, face name; the XML spells the face name first.
    let mut take = |bit: i64| -> Option<&Brace> {
        if mask & (1 << bit) == 0 {
            return None;
        }
        let value = fields.get(position);
        position += 1;
        value
    };
    let mut values: Vec<(&'static str, String)> = Vec::new();
    if let Some(value) = take(1) {
        values.push(("height", height(value)?));
    }
    if let Some(value) = take(2) {
        values.push(("bold", bold(value)?));
    }
    for (bit, name) in [(3, "italic"), (4, "underline"), (5, "strikeout")] {
        if let Some(value) = take(bit) {
            values.push((name, flag(value)?));
        }
    }
    if let Some(value) = take(0) {
        out.push(("faceName", xml_text(string(value)?)));
    }
    out.extend(values);
    out.push(("kind", kind_text.to_string()));
    if atom(item(fields, position)?)? != "1" {
        bail!("unexpected font tail {}", short(node));
    }
    if mask & (1 << 9) != 0 {
        out.push(("scale", atom(item(fields, position + 1)?)?.to_string()));
    }
    Ok(out)
}

/// `{"#",<type>,<n>,<value>[,0]}` -> the value member.
fn typed_payload<'a>(node: &'a Brace, type_id: &str) -> Result<&'a Brace> {
    let fields = list(node)?;
    if fields.first().and_then(Brace::as_str) != Some("#") || atom(item(fields, 1)?)? != type_id {
        bail!("expected a {type_id} value: {}", short(node));
    }
    item(fields, 3)
}

/// `{3,<kind>,<value>,<header>}`
fn style_item(payload: &Brace, names: &NameIndex) -> Result<Element> {
    let fields = record(payload, "3", "StyleItem")?;
    let head = header(item(fields, 3)?)?;
    let value = item(fields, 2)?;
    let kind_raw = atom(item(fields, 1)?)?;
    const STYLE_ITEM_TYPES: [&str; 3] = ["Color", "Font", "Border"];
    let type_name = kind_raw
        .parse::<usize>()
        .ok()
        .and_then(|idx| STYLE_ITEM_TYPES.get(idx).copied())
        .ok_or_else(|| anyhow!("unknown style item kind {kind_raw}"))?;
    let value_fields = list(value)?;
    let value_type = atom(item(value_fields, 1)?)?;
    let element = match value_type {
        COLOR_TYPE => leaf(
            "Value",
            color_text(typed_payload(value, COLOR_TYPE)?, names)?,
        )
        .attr("type", "v8ui:Color"),
        FONT_TYPE => {
            let mut element = el("Value").attr("type", "v8ui:Font");
            for (key, text) in font_attributes(typed_payload(value, FONT_TYPE)?, names)? {
                element = element.attr(key, text);
            }
            element
        }
        BORDER_TYPE => {
            let border = list(typed_payload(value, BORDER_TYPE)?)?;
            let style = code_text(item(border, 3)?, border::CONTROL_BORDER_STYLES)?;
            el("Value")
                .attr("type", "v8ui:Border")
                .attr("width", atom(item(border, 4)?)?)
                .child(leaf("v8ui:style", style).attr("type", "v8ui:ControlBorderType"))
        }
        other => bail!("unknown style item value type {other}"),
    };
    let properties = header_properties(&head)?
        .child(leaf("Type", type_name))
        .child(element);
    Ok(object("StyleItem", &head.uuid).child(properties))
}

/// `{0,<header>,<colour>}` (8.5)
fn palette_color(payload: &Brace, names: &NameIndex) -> Result<Element> {
    let fields = record(payload, "0", "PaletteColor")?;
    let head = header(item(fields, 1)?)?;
    let properties =
        header_properties(&head)?.child(leaf("Color", color_text(item(fields, 2)?, names)?));
    Ok(object("PaletteColor", &head.uuid).child(properties))
}

// ---------------------------------------------------------------------------
// Names.

/// What a common object's row contributes to a name index.
pub(crate) fn names(kind: &str, row: &Brace) -> Result<ObjectNames> {
    if kind == "Interface" {
        return Ok(crate::metadata_model::interface::Interface::from_brace(row)?.names());
    }
    if kind == "ExternalDataSource" {
        return crate::metadata_model::external_data_source::names(row);
    }
    if let Some(codec) = crate::metadata_model::ir_codec::for_kind(kind) {
        return crate::metadata_model::ir_codec::names(codec, row);
    }
    let root = list(row)?;
    let fields = list(item(root, 1)?)?;
    use ibcmd_format_schema::metadata_kind::{CommonObjectKind as K, common_object_kind};
    let head = match common_object_kind(kind) {
        Some(K::CommonPicture | K::CommonTemplate | K::Role | K::Style | K::PaletteColor) => {
            header(item(fields, 1)?)?
        }
        Some(K::StyleItem) => header(item(fields, 3)?)?,
        _ => bail!("{kind} is not a common kind"),
    };
    Ok(ObjectNames {
        type_definition: None,
        uuid: head.uuid.clone(),
        full_name: format!("{kind}.{}", head.name),
        children: Vec::new(),
        types: Vec::new(),
        string_types: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::metadata_model::ObjectXml;
    use crate::metadata_model::export::write_document;
    use crate::metadata_model::objects::parts::Compat;
    use crate::metadata_model::types::tests::{context, element};

    /// XML -> row (the load direction) -> model -> XML: the same text.
    fn round_trip(kind: &str, xml: &str) {
        let context = context();
        let original = element(xml);
        let object = ObjectXml {
            element: &original,
            kind,
            uuid: Element::attr(&original, "uuid")
                .unwrap_or_default()
                .to_string(),
            name: original
                .path(&["Properties", "Name"])
                .map(|name| name.text.clone())
                .unwrap_or_default(),
            path: Path::new("."),
        };
        let row = super::super::compile(&object, &context).unwrap();
        let export = ExportContext {
            names: NameIndex::from_config_index(&context.index),
            version: "2.20".to_string(),
            compat: Compat(8, 3, 27),
        };
        let decoded = decode(kind, &row, &export).unwrap();
        assert_eq!(
            write_document(&decoded, "2.20"),
            write_document(&original, "2.20")
        );
        assert_eq!(
            names(kind, &row).unwrap().full_name,
            format!("{kind}.{}", object.name)
        );
    }

    #[test]
    fn style_items_round_trip() {
        round_trip(
            "StyleItem",
            r##"<StyleItem uuid="2d2a4e7c-0000-4000-8000-000000000001"><Properties><Name>Шрифт</Name><Synonym/><Comment/><Type>Font</Type><Value xsi:type="v8ui:Font" ref="style:NormalTextFont" height="10" bold="true" kind="StyleItem"/></Properties></StyleItem>"##,
        );
        round_trip(
            "StyleItem",
            r##"<StyleItem uuid="2d2a4e7c-0000-4000-8000-000000000002"><Properties><Name>Цвет</Name><Synonym/><Comment/><Type>Color</Type><Value xsi:type="v8ui:Color">#FFEC9D</Value></Properties></StyleItem>"##,
        );
        round_trip(
            "StyleItem",
            r##"<StyleItem uuid="2d2a4e7c-0000-4000-8000-000000000003"><Properties><Name>Шрифт2</Name><Synonym/><Comment/><Type>Font</Type><Value xsi:type="v8ui:Font" faceName="Arial" height="8" bold="false" italic="false" underline="false" strikeout="false" kind="Absolute" scale="100"/></Properties></StyleItem>"##,
        );
    }

    #[test]
    fn a_web_service_round_trips_with_a_declared_namespace() {
        round_trip(
            "WebService",
            r##"<WebService uuid="300c8045-655d-41da-bf92-d3de432334e1"><Properties><Name>Сервис</Name><Synonym/><Comment/><Namespace>http://www.1c.ru/test</Namespace><XDTOPackages><xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState><xr:Value xsi:type="xs:string">http://v8.1c.ru/8.1/data/core</xr:Value></xr:Item></XDTOPackages><DescriptorFileName>ws.1cws</DescriptorFileName><ReuseSessions>DontUse</ReuseSessions><SessionMaxAge>20</SessionMaxAge></Properties><ChildObjects><Operation uuid="0dd304ca-64fa-498e-b327-3219a9ef243e"><Properties><Name>Ping</Name><Synonym/><Comment/><XDTOReturningValueType xmlns:d6p1="http://www.1c.ru/test/Message">d6p1:Answer</XDTOReturningValueType><Nillable>false</Nillable><Transactioned>false</Transactioned><ProcedureName>Ping</ProcedureName><DataLockControlMode>Managed</DataLockControlMode></Properties><ChildObjects><Parameter uuid="4b7df58c-b9fb-4e11-875a-9b1990515b8d"><Properties><Name>Data</Name><Synonym/><Comment/><XDTOValueType>v8:ValueStorage</XDTOValueType><Nillable>true</Nillable><TransferDirection>InOut</TransferDirection></Properties></Parameter></ChildObjects></Operation></ChildObjects></WebService>"##,
        );
    }

    #[test]
    fn a_common_command_round_trips() {
        round_trip(
            "CommonCommand",
            r##"<CommonCommand uuid="dc4b6b3e-8f6a-4375-bcf3-ce827153474a"><Properties><Name>Команда</Name><Synonym/><Comment/><Group>FormCommandBarImportant</Group><Representation>Picture</Representation><ToolTip><v8:item><v8:lang>ru</v8:lang><v8:content>Подсказка</v8:content></v8:item></ToolTip><Picture><xr:Ref>StdPicture.Print</xr:Ref><xr:LoadTransparent>true</xr:LoadTransparent></Picture><Shortcut>Ctrl+Shift+P</Shortcut><IncludeHelpInContents>false</IncludeHelpInContents><CommandParameterType><v8:Type>cfg:CatalogRef.Валюты</v8:Type></CommandParameterType><ParameterUseMode>Multiple</ParameterUseMode><ModifiesData>true</ModifiesData><OnMainServerUnavalableBehavior>Auto</OnMainServerUnavalableBehavior></Properties></CommonCommand>"##,
        );
    }
}
