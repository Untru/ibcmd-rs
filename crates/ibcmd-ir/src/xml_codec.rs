//! Single-pass, schema-driven Designer XML codec (`Designer XML <-> IrObject`).
//!
//! Emits exact native Designer XML formatting (UTF-8 BOM, CRLF, tab indentation,
//! self-closing empty tags, profile `version="2.20"/"2.21"/"2.22"`, `xmlns:pal`
//! only for `>= V8_5_1`) directly from [`ResolvedSchema`].

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::{ObjectKind, ProfileId, ResolvedSchema, ValueKind, XmlEmptyStyle};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::ir::{
    IrObject, IrValue, LocalizedText, PictureIr, check_profile_representability,
    validate_profile_compatibility,
};

const UTF8_BOM: &str = "\u{feff}";

const XML_HEADER_2_20: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
    "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
    "xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" ",
    "xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" ",
    "xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" ",
    "xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" ",
    "xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" ",
    "xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" ",
    "xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" ",
    "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
    "xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" ",
    "xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" ",
    "xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" ",
    "xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" ",
    "xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" ",
    "xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" ",
    "xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" ",
    "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
    "version=\"2.20\">\r\n",
);

const XML_HEADER_2_21_PREFIX: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n",
    "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" ",
    "xmlns:app=\"http://v8.1c.ru/8.2/managed-application/core\" ",
    "xmlns:cfg=\"http://v8.1c.ru/8.1/data/enterprise/current-config\" ",
    "xmlns:cmi=\"http://v8.1c.ru/8.2/managed-application/cmi\" ",
    "xmlns:ent=\"http://v8.1c.ru/8.1/data/enterprise\" ",
    "xmlns:lf=\"http://v8.1c.ru/8.2/managed-application/logform\" ",
    "xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\" ",
    "xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" ",
    "xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" ",
    "xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" ",
    "xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" ",
    "xmlns:web=\"http://v8.1c.ru/8.1/data/ui/colors/web\" ",
    "xmlns:win=\"http://v8.1c.ru/8.1/data/ui/colors/windows\" ",
    "xmlns:xen=\"http://v8.1c.ru/8.3/xcf/enums\" ",
    "xmlns:xpr=\"http://v8.1c.ru/8.3/xcf/predef\" ",
    "xmlns:xr=\"http://v8.1c.ru/8.3/xcf/readable\" ",
    "xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" ",
    "xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" ",
    "version=\"",
);

// ---------------------------------------------------------------------------
// Minimal DOM helper for strict parsing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub(crate) struct XmlNode {
    pub local: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub children: Vec<XmlNode>,
}

impl XmlNode {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn child(&self, local: &str) -> Option<&XmlNode> {
        self.children.iter().find(|c| c.local == local)
    }
}

pub(crate) fn parse_xml_root(bytes: &[u8]) -> Result<XmlNode> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|e| anyhow!("XML is not UTF-8: {e}"))?;
    let mut reader = Reader::from_str(text);
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut root: Option<XmlNode> = None;

    let make_node = |e: &BytesStart<'_>, reader: &Reader<&[u8]>| -> Result<XmlNode> {
        let qname = String::from_utf8(e.name().as_ref().to_vec())?;
        let local = qname
            .rsplit_once(':')
            .map_or(qname.as_str(), |(_, l)| l)
            .to_owned();
        let mut attrs = Vec::new();
        for attr in e.attributes().with_checks(false) {
            let attr = attr?;
            let key = String::from_utf8(attr.key.as_ref().to_vec())?;
            let val = attr
                .decode_and_unescape_value(reader.decoder())?
                .into_owned();
            attrs.push((key, val));
        }
        Ok(XmlNode {
            local,
            attrs,
            text: String::new(),
            children: Vec::new(),
        })
    };

    loop {
        match reader.read_event()? {
            Event::Start(e) => {
                stack.push(make_node(&e, &reader)?);
            }
            Event::Empty(e) => {
                let node = make_node(&e, &reader)?;
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(node);
                } else {
                    root = Some(node);
                }
            }
            Event::Text(e) => {
                if let Some(top) = stack.last_mut() {
                    let s = e.decode()?.into_owned();
                    let unescaped = quick_xml::escape::unescape(&s)?.into_owned();
                    top.text.push_str(&unescaped);
                }
            }
            Event::CData(e) => {
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&e.decode()?);
                }
            }
            Event::GeneralRef(e) => {
                if let Some(top) = stack.last_mut() {
                    if let Some(ch) = e.resolve_char_ref()? {
                        top.text.push(ch);
                    } else {
                        let name = e.decode()?;
                        let resolved = match name.as_ref() {
                            "amp" => "&",
                            "lt" => "<",
                            "gt" => ">",
                            "quot" => "\"",
                            "apos" => "'",
                            other => bail!("unsupported XML entity reference `&{other};`"),
                        };
                        top.text.push_str(resolved);
                    }
                }
            }
            Event::End(_) => {
                let finished = stack.pop().ok_or_else(|| anyhow!("unbalanced XML end"))?;
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(finished);
                } else {
                    root = Some(finished);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }

    root.ok_or_else(|| anyhow!("empty XML document"))
}

// ---------------------------------------------------------------------------
// Metadata XML Decode / Encode
// ---------------------------------------------------------------------------

/// Decodes a Designer `<MetaDataObject>` XML file into [`IrObject`] using `ResolvedSchema`.
///
/// When `strict_unknown` is `true`, any XML child inside `<Properties>` that is
/// not declared in `ResolvedSchema(kind, profile)` fails closed.
pub fn decode_metadata_xml(
    bytes: &[u8],
    kind: ObjectKind,
    profile: ProfileId,
    strict_unknown: bool,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve(kind, profile);
    let doc = parse_xml_root(bytes)?;
    if doc.local != "MetaDataObject" {
        bail!("expected <MetaDataObject>, got <{}>", doc.local);
    }
    let obj_node = doc
        .child(kind.xml_name())
        .ok_or_else(|| anyhow!("missing <{}> root element", kind.xml_name()))?;
    let uuid = obj_node
        .attr("uuid")
        .ok_or_else(|| anyhow!("<{}> missing uuid attribute", kind.xml_name()))?;
    let mut object = IrObject::new(kind, uuid);

    let props = obj_node
        .child("Properties")
        .ok_or_else(|| anyhow!("<{}> missing <Properties>", kind.xml_name()))?;

    for child in &props.children {
        let Some(spec) = schema.field_by_xml(&child.local) else {
            if strict_unknown {
                bail!(
                    "{kind:?}@{profile:?}: unrecognized XML property <{}>",
                    child.local
                );
            }
            continue;
        };
        let value = decode_xml_field(child, spec.value_kind)?;
        object.set(spec.id, value);
    }

    if let (Some(child_tag), Some(child_objects)) =
        (schema.child_xml_tag, obj_node.child("ChildObjects"))
    {
        for child in &child_objects.children {
            if child.local != child_tag {
                if strict_unknown {
                    bail!(
                        "{kind:?}@{profile:?}: unexpected child <{}> in <ChildObjects>",
                        child.local
                    );
                }
                continue;
            }
            object.child_names.push(child.text.trim().to_owned());
        }
    }

    validate_profile_compatibility(&object, profile)?;
    Ok(object)
}

fn decode_xml_field(node: &XmlNode, kind: ValueKind) -> Result<IrValue> {
    match kind {
        ValueKind::Localized => {
            let mut pairs = LocalizedText::new();
            for item in &node.children {
                if item.local != "item" {
                    bail!("expected <v8:item>, got <{}>", item.local);
                }
                let lang = item
                    .child("lang")
                    .ok_or_else(|| anyhow!("localized item missing <v8:lang>"))?
                    .text
                    .clone();
                let content = item
                    .child("content")
                    .map(|c| c.text.replace("\r\n", "\n"))
                    .unwrap_or_default();
                pairs.push((lang, content));
            }
            Ok(IrValue::Localized(pairs))
        }
        ValueKind::DesignTimeRefList { expected_kind } => {
            if !node.text.trim().is_empty() {
                bail!("<{}> holds unexpected direct text", node.local);
            }
            let mut refs = Vec::with_capacity(node.children.len());
            for item in &node.children {
                if item.local != "Item" {
                    bail!("<{}> holds unexpected child <{}>", node.local, item.local);
                }
                let text = item.text.trim();
                if let Some(expected) = expected_kind
                    && !text.starts_with(&format!("{expected}."))
                {
                    bail!("<{}> expected `{expected}.*`, got `{text}`", node.local);
                }
                refs.push(text.to_owned());
            }
            Ok(IrValue::RefList(refs))
        }
        ValueKind::Picture => {
            let Some(ref_node) = node.child("Ref") else {
                return Ok(IrValue::Picture(PictureIr::Empty));
            };
            let load_transparent = node
                .child("LoadTransparent")
                .map(|n| n.text.trim() == "true")
                .unwrap_or(true);
            Ok(IrValue::Picture(PictureIr::Ref {
                reference: ref_node.text.trim().to_owned(),
                load_transparent,
            }))
        }
        other => IrValue::parse_text(other, Some(&node.text)),
    }
}

/// Encodes [`IrObject`] into exact native Designer XML (UTF-8 BOM, CRLF, tabs)
/// directly in `profile`'s canonical property order.
pub fn encode_metadata_xml(object: &IrObject, profile: ProfileId) -> Result<String> {
    check_profile_representability(object, profile)?;
    validate_profile_compatibility(object, profile)?;
    let schema = ResolvedSchema::resolve(object.kind, profile);

    let mut out = String::with_capacity(2048);
    out.push_str(UTF8_BOM);
    if profile.has_palette_namespace() {
        out.push_str(XML_HEADER_2_21_PREFIX);
        out.push_str(profile.xml_version());
        out.push_str("\">\r\n");
    } else {
        out.push_str(XML_HEADER_2_20);
    }

    let root_tag = object.kind.xml_name();
    out.push_str(&format!("\t<{root_tag} uuid=\"{}\">\r\n", object.uuid));
    out.push_str("\t\t<Properties>\r\n");

    for spec in schema.xml_fields_in_order() {
        let Some(value) = object.get(spec.id) else {
            if spec.xml.empty_style == XmlEmptyStyle::SelfClosing {
                if let Some(default_xml) = spec.xml.default_xml {
                    out.push_str(&format!(
                        "\t\t\t<{}>{}</{}>\r\n",
                        spec.xml.tag,
                        escape_xml(default_xml),
                        spec.xml.tag
                    ));
                } else {
                    let empty_allowed = match spec.value_kind {
                        ValueKind::Str
                        | ValueKind::Uuid
                        | ValueKind::Localized
                        | ValueKind::DesignTimeRef { .. }
                        | ValueKind::DesignTimeRefList { .. }
                        | ValueKind::Picture => true,
                        ValueKind::Enum(map) => map.from_xml(None).is_some(),
                        ValueKind::Bool | ValueKind::Int | ValueKind::VersionToken => false,
                    };
                    if !empty_allowed {
                        bail!(
                            "{:?}@{profile:?}: missing required field `{}` (no XML default)",
                            object.kind,
                            spec.id.0
                        );
                    }
                    out.push_str(&format!("\t\t\t<{}/>\r\n", spec.xml.tag));
                }
            }
            continue;
        };
        write_xml_field(
            &mut out,
            "\t\t\t",
            spec.xml.tag,
            spec.xml.empty_style,
            spec.xml.default_xml,
            value,
        )?;
    }

    out.push_str("\t\t</Properties>\r\n");
    if let Some(child_tag) = schema.child_xml_tag {
        if object.child_names.is_empty() {
            out.push_str("\t\t<ChildObjects/>\r\n");
        } else {
            out.push_str("\t\t<ChildObjects>\r\n");
            for child_name in &object.child_names {
                out.push_str(&format!(
                    "\t\t\t<{child_tag}>{}</{child_tag}>\r\n",
                    escape_xml(child_name)
                ));
            }
            out.push_str("\t\t</ChildObjects>\r\n");
        }
    }
    out.push_str(&format!("\t</{root_tag}>\r\n"));
    out.push_str("</MetaDataObject>");
    Ok(out)
}

/// Encodes form root or form control properties directly in `profile`'s XML
/// order (omitting properties equal to default when `XmlEmptyStyle::OmitWhenDefault`).
pub fn encode_form_element_properties_xml(
    object: &IrObject,
    profile: ProfileId,
    indent: &str,
) -> Result<String> {
    check_profile_representability(object, profile)?;
    let schema = ResolvedSchema::resolve(object.kind, profile);
    let mut out = String::new();
    for spec in schema.xml_fields_in_order() {
        if let Some(value) = object.get(spec.id) {
            write_xml_field(
                &mut out,
                indent,
                spec.xml.tag,
                spec.xml.empty_style,
                spec.xml.default_xml,
                value,
            )?;
        }
    }
    Ok(out)
}

/// Decodes form root or form control property children directly against `ResolvedSchema`.
pub fn decode_form_element_properties_xml(
    xml_fragment: &str,
    kind: ObjectKind,
    profile: ProfileId,
) -> Result<IrObject> {
    let schema = ResolvedSchema::resolve(kind, profile);
    let doc = parse_xml_root(xml_fragment.as_bytes())?;
    let mut object = IrObject::new(kind, "");
    for child in &doc.children {
        let Some(spec) = schema.field_by_xml(&child.local) else {
            bail!(
                "{kind:?}@{profile:?}: property <{}> is not supported in this profile",
                child.local
            );
        };
        let value = decode_xml_field(child, spec.value_kind)?;
        object.set(spec.id, value);
    }
    Ok(object)
}

fn write_xml_field(
    out: &mut String,
    indent: &str,
    tag: &str,
    empty_style: XmlEmptyStyle,
    default_xml: Option<&str>,
    value: &IrValue,
) -> Result<()> {
    if empty_style == XmlEmptyStyle::OmitWhenDefault && value.matches_default(default_xml) {
        return Ok(());
    }
    match value {
        IrValue::Bool(b) => {
            out.push_str(&format!(
                "{indent}<{tag}>{}</{tag}>\r\n",
                if *b { "true" } else { "false" }
            ));
        }
        IrValue::Int(n) => {
            out.push_str(&format!("{indent}<{tag}>{n}</{tag}>\r\n"));
        }
        IrValue::Str(s) | IrValue::Uuid(s) | IrValue::Ref(s) => {
            if s.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag}>{}</{tag}>\r\n", escape_xml(s)));
            }
        }
        IrValue::Enum(None) => {
            if empty_style == XmlEmptyStyle::SelfClosing {
                out.push_str(&format!("{indent}<{tag}/>\r\n"));
            }
        }
        IrValue::Enum(Some(s)) => {
            out.push_str(&format!("{indent}<{tag}>{}</{tag}>\r\n", escape_xml(s)));
        }
        IrValue::Localized(pairs) => {
            if pairs.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                for (lang, text) in pairs {
                    out.push_str(&format!("{indent}\t<v8:item>\r\n"));
                    out.push_str(&format!(
                        "{indent}\t\t<v8:lang>{}</v8:lang>\r\n",
                        escape_xml(lang)
                    ));
                    out.push_str(&format!(
                        "{indent}\t\t<v8:content>{}</v8:content>\r\n",
                        escape_xml(&text.replace('\n', "\r\n"))
                    ));
                    out.push_str(&format!("{indent}\t</v8:item>\r\n"));
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::RefList(refs) => {
            if refs.is_empty() {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            } else {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                for r in refs {
                    out.push_str(&format!(
                        "{indent}\t<xr:Item xsi:type=\"xr:MDObjectRef\">{}</xr:Item>\r\n",
                        escape_xml(r)
                    ));
                }
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        }
        IrValue::Picture(picture) => match picture {
            PictureIr::Empty => {
                if empty_style == XmlEmptyStyle::SelfClosing {
                    out.push_str(&format!("{indent}<{tag}/>\r\n"));
                }
            }
            PictureIr::Ref {
                reference,
                load_transparent,
            } => {
                out.push_str(&format!("{indent}<{tag}>\r\n"));
                out.push_str(&format!(
                    "{indent}\t<xr:Ref>{}</xr:Ref>\r\n",
                    escape_xml(reference)
                ));
                out.push_str(&format!(
                    "{indent}\t<xr:LoadTransparent>{}</xr:LoadTransparent>\r\n",
                    if *load_transparent { "true" } else { "false" }
                ));
                out.push_str(&format!("{indent}</{tag}>\r\n"));
            }
        },
    }
    Ok(())
}

pub(crate) fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}
