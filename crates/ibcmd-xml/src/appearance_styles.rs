//! Resolve conditional appearance QNames before detaching either settings
//! subtree. Only the typed value spans may change in the native transcription.
use std::fmt::Write;
use std::ops::Range;

use crate::edits::{XmlEditError, borrowed_span};
use ibcmd_form_schema::appearance::{
    COLOR_TYPE, DATA_UI_NS, DCS_CORE_NS, DCS_SETTINGS_NS, FILTER_NAME, FONT_REF, FORM_NS,
    SECTION_NAME, TYPE, VALUE_NAME, XS_NS, XSI_NS, is_filter_value, physical_reference_uuid,
};
use ibcmd_form_schema::embedded_spreadsheet::{STYLE_COLOR_NAMESPACE, canonical_color_prefix};
use quick_xml::NsReader;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{QName, ResolveResult};

type ReadResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// A style, or a different UI color whose prefix shadows the storage
/// document's style binding.
pub struct Reference {
    pub span: Range<usize>,
    pub in_list: bool,
    pub name: String,
    canonical_prefix: &'static str,
}

impl Reference {
    pub fn is_style(&self) -> bool {
        self.canonical_prefix == "style"
    }

    pub fn canonical(&self) -> String {
        format!("{}:{}", self.canonical_prefix, self.name)
    }
}

enum Value {
    Color,
    Font,
    String,
}

fn value_type(reader: &NsReader<&[u8]>, node: &BytesStart<'_>) -> ReadResult<Option<Value>> {
    for attr in node.attributes() {
        let attr = attr?;
        let (ns, key) = reader.resolve_attribute(attr.key);
        if key.as_ref() == TYPE && matches!(ns, ResolveResult::Bound(uri) if uri.as_ref() == XSI_NS)
        {
            let value = attr.decode_and_unescape_value(reader.decoder())?;
            let (ns, ty) = reader.resolve_element(QName(value.trim().as_bytes()));
            if let ResolveResult::Bound(uri) = ns {
                return Ok(match (uri.as_ref(), ty.as_ref()) {
                    (DATA_UI_NS, COLOR_TYPE) => Some(Value::Color),
                    (DATA_UI_NS, b"Font") => Some(Value::Font),
                    (XS_NS, b"string") => Some(Value::String),
                    _ => None,
                });
            }
        }
    }
    Ok(None)
}

/// Read the scalar with plain events so the namespace stack stays balanced.
fn scalar<'a>(reader: &mut NsReader<&'a [u8]>, xml: &'a str) -> ReadResult<&'a str> {
    let start = usize::try_from(reader.buffer_position())?;
    loop {
        let end = usize::try_from(reader.buffer_position())?;
        match reader.read_event()? {
            Event::Text(_) | Event::GeneralRef(_) => {}
            Event::End(_) => return Ok(&xml[start..end]),
            _ => return Err("expected a scalar conditional appearance value".into()),
        }
    }
}

/// Resolve type and value in the same scope, including declarations on
/// the value itself. References are returned in source order.
pub fn references(form: &str) -> Result<Vec<Reference>, XmlEditError> {
    read(form, None).map_err(|error| XmlEditError::new(error.to_string()))
}

fn read(form: &str, mut comparison: Option<&mut Comparison>) -> ReadResult<Vec<Reference>> {
    if !form.contains("ConditionalAppearance")
        && !form.contains("conditionalAppearance")
        && !form.contains("ListSettings")
    {
        return Ok(Vec::new());
    }
    let xml = form.trim_start_matches('\u{feff}');
    let mut reader = NsReader::from_str(xml);
    let mut section = None;
    let mut list_settings = false;
    let mut filter_depth = 0usize;
    let mut references = Vec::new();
    loop {
        let event = reader.read_event()?;
        let empty = matches!(event, Event::Empty(_));
        let node = match event {
            Event::Start(node) | Event::Empty(node) => node,
            Event::End(node) => {
                if let (ResolveResult::Bound(uri), local) = reader.resolve_element(node.name()) {
                    match (uri.as_ref(), local.as_ref()) {
                        (FORM_NS, SECTION_NAME) | (DCS_SETTINGS_NS, b"conditionalAppearance") => {
                            section = None;
                        }
                        (FORM_NS, b"ListSettings") => list_settings = false,
                        (DCS_SETTINGS_NS, FILTER_NAME) => filter_depth -= 1,
                        _ => {}
                    }
                }
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        let (ResolveResult::Bound(uri), local) = reader.resolve_element(node.name()) else {
            continue;
        };
        let position = match (uri.as_ref(), local.as_ref()) {
            (FORM_NS, b"ListSettings") if !empty => {
                list_settings = true;
                continue;
            }
            (DCS_SETTINGS_NS, FILTER_NAME) if !empty => {
                filter_depth += 1;
                continue;
            }
            (FORM_NS, SECTION_NAME) | (DCS_SETTINGS_NS, b"conditionalAppearance") if !empty => {
                if section.is_some() {
                    return Err("nested conditional appearance".into());
                }
                section = Some(uri.as_ref() == DCS_SETTINGS_NS);
                continue;
            }
            (DCS_CORE_NS, VALUE_NAME) => section,
            // A list also has a filter outside its conditional appearance.
            (ns, name) if filter_depth > 0 && is_filter_value(ns, name) => {
                section.or(list_settings.then_some(true))
            }
            _ => continue,
        };
        if position.is_none() && comparison.is_none() {
            continue;
        }
        let ty = value_type(&reader, &node)?;
        if !empty
            && matches!(ty, Some(Value::String))
            && let Some(compare) = &mut comparison
        {
            let text = scalar(&mut reader, xml)?;
            if !text.is_empty() {
                compare.record(form, text, "string", &quick_xml::escape::unescape(text)?)?;
            }
            continue;
        }
        let Some(in_list) = position else {
            continue;
        };
        let font;
        let raw = match ty {
            Some(Value::Color) if !empty => scalar(&mut reader, xml)?.trim(),
            Some(Value::Font) => {
                let Some(attr) = node.try_get_attribute(FONT_REF)? else {
                    continue;
                };
                font = attr;
                std::str::from_utf8(&font.value)?.trim()
            }
            _ => continue,
        };
        let value = quick_xml::escape::unescape(raw)?;
        if physical_reference_uuid(&value).is_some() {
            continue;
        }
        let Some((prefix, name)) = value.split_once(':') else {
            continue;
        };
        let (ns, _) = reader.resolve_element(QName(value.as_bytes()));
        let ResolveResult::Bound(uri) = ns else {
            return Err(format!("undeclared conditional appearance prefix in {value}").into());
        };
        let namespace = std::str::from_utf8(uri.as_ref())?;
        if let Some(compare) = &mut comparison
            && let Some(kind) = canonical_color_prefix(namespace)
        {
            compare.record(form, raw, kind, name)?;
        }
        if namespace != STYLE_COLOR_NAMESPACE && prefix != "style" {
            continue;
        }
        let canonical_prefix = canonical_color_prefix(namespace)
            .ok_or_else(|| format!("unsupported conditional appearance namespace {namespace}"))?;
        if !crate::names::is_ncname(prefix) || !crate::names::is_ncname(name) {
            return Err(format!("invalid appearance reference {value}").into());
        }
        // A detached settings document supplies the canonical prefixes.
        // A local declaration would override that binding after rewriting.
        if prefix != canonical_prefix {
            let spelling = format!("{canonical_prefix}:{name}");
            if let (ResolveResult::Bound(bound), _) =
                reader.resolve_element(QName(spelling.as_bytes()))
                && bound != uri
            {
                return Err(format!("conflicting {canonical_prefix} binding for {value}").into());
            }
        }
        references.push(Reference {
            span: borrowed_span(form.as_bytes(), raw.as_bytes())?,
            in_list,
            name: name.to_owned(),
            canonical_prefix,
        });
    }
    Ok(references)
}

/// Keep typed values on their elements when properties move. A string
/// like "style:Caption" must not keep an unused namespace binding alive.
#[derive(Default)]
struct Comparison {
    xml: String,
    cursor: usize,
}

impl Comparison {
    fn record(&mut self, form: &str, raw: &str, kind: &str, value: &str) -> ReadResult<()> {
        let span = borrowed_span(form.as_bytes(), raw.as_bytes())?;
        self.xml.push_str(&form[self.cursor..span.start]);
        // Braces cannot be a QName prefix. Hex keeps decoded text exact
        // through XML parsing, including quotes, colons and explicit CR.
        write!(self.xml, "{{{kind}}}:")?;
        for byte in value.bytes() {
            write!(self.xml, "{byte:02x}")?;
        }
        self.cursor = span.end;
        Ok(())
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let bytes = crate::form_comparison_xml(bytes);
        let form = std::str::from_utf8(&bytes).ok()?;
        let mut comparison = Self::default();
        read(form, Some(&mut comparison)).ok()?;
        if comparison.cursor == 0 {
            return None;
        }
        comparison.xml.push_str(&form[comparison.cursor..]);
        Some(comparison)
    }
}

pub fn equivalent(left: &[u8], right: &[u8]) -> bool {
    equivalent_with(left, right, crate::stored_form_equal)
}

/// Resolving typed values must preserve the caller's sibling order rules.
pub fn equivalent_with(left: &[u8], right: &[u8], equal: fn(&[u8], &[u8]) -> bool) -> bool {
    let (Some(left), Some(right)) = (Comparison::parse(left), Comparison::parse(right)) else {
        return false;
    };
    equal(left.xml.as_bytes(), right.xml.as_bytes())
}

/// The raw section can carry a namespace declaration on its opening tag.
pub fn form_section(xml: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(xml)
        .ok()?
        .trim_start_matches('\u{feff}');
    if !text.contains("ConditionalAppearance") {
        return None;
    }
    let mut reader = NsReader::from_str(text);
    let mut start = None;
    loop {
        let at = usize::try_from(reader.buffer_position()).ok()?;
        match reader.read_event().ok()? {
            Event::Start(node) if node.name().as_ref() == SECTION_NAME => start = Some(at),
            Event::End(node) if node.name().as_ref() == SECTION_NAME => {
                let end = usize::try_from(reader.buffer_position()).ok()?;
                return Some(text.get(start?..end)?.to_owned());
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

/// Keep the native line layout and any local declarations in the section.
pub fn settings_body(section: &str) -> String {
    section
        .replacen("<ConditionalAppearance", "<conditionalAppearance", 1)
        .replace("</ConditionalAppearance>", "</conditionalAppearance>")
        .replace("<dcsset:", "<")
        .replace("</dcsset:", "</")
        .replace("xsi:type=\"dcsset:", "xsi:type=\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_physical_style_reference_can_bypass_prefix_resolution() {
        let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"
            xmlns:c="http://v8.1c.ru/8.1/data-composition-system/core"
            xmlns:t="http://www.w3.org/2001/XMLSchema-instance"
            xmlns:ui="http://v8.1c.ru/8.1/data/ui">
            <Attributes><ConditionalAppearance>
            <c:value t:type="ui:Color">REF</c:value>
            <c:value t:type="ui:Font" ref="REF"/>
            </ConditionalAppearance></Attributes></Form>"#;
        let physical = form.replace("REF", "0:12345678-9abc-4def-8012-3456789abcde");
        assert!(references(&physical).unwrap().is_empty());
        for invalid in [
            "0:Missing",
            "0:123456789abc4def80123456789abcde",
            "0:12345678-9abc-4def-8012-3456789abcdg",
            "1:12345678-9abc-4def-8012-3456789abcde",
            "unknown:Accent",
        ] {
            assert!(references(&form.replace("REF", invalid)).is_err());
        }
    }

    #[test]
    fn typed_filter_operands_keep_their_scope_and_owner() {
        let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"
            xmlns:s="http://v8.1c.ru/8.1/data-composition-system/settings"
            xmlns:v8="http://v8.1c.ru/8.1/data/core"
            xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
            xmlns:ui="http://v8.1c.ru/8.1/data/ui"
            xmlns:xs="http://www.w3.org/2001/XMLSchema"
            xmlns:p="http://v8.1c.ru/8.1/data/ui/style">
            <Attributes><Attribute><Settings><ListSettings>
            <s:filter><s:right xsi:type="ui:Color">p:List</s:right></s:filter>
            </ListSettings></Settings></Attribute>
            <ConditionalAppearance><s:filter>
            <s:right xsi:type="ui:Font" ref="p:Caption"/>
            <s:right xsi:type="v8:ValueListType">
              <v8:value xsi:type="ui:Color">p:Accent</v8:value>
              <v8:value xsi:type="xs:string">p:Literal</v8:value>
              <v8:value xsi:type="ui:Font" ref="p:Body"/>
            </s:right></s:filter></ConditionalAppearance></Attributes></Form>"#;
        let refs = references(form).unwrap();
        assert_eq!(
            refs.iter()
                .map(|r| (r.name.as_str(), r.in_list))
                .collect::<Vec<_>>(),
            [
                ("List", true),
                ("Caption", false),
                ("Accent", false),
                ("Body", false)
            ]
        );
        let native = form
            .replace("xmlns:p=", "xmlns:style=")
            .replace(">p:", ">style:")
            .replace("ref=\"p:", "ref=\"style:")
            .replace("style:Literal", "p:Literal");
        assert!(equivalent(form.as_bytes(), native.as_bytes()));
        for value in ["Caption", "Accent", "Body", "Literal"] {
            assert!(!equivalent(
                form.as_bytes(),
                native.replace(value, "Other").as_bytes()
            ));
        }
    }

    #[test]
    fn native_prefix_and_literal_filter_text_compare_independently() {
        let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"
            xmlns:c="http://v8.1c.ru/8.1/data-composition-system/core"
            xmlns:s="http://v8.1c.ru/8.1/data-composition-system/settings"
            xmlns:t="http://www.w3.org/2001/XMLSchema-instance"
            xmlns:ui="http://v8.1c.ru/8.1/data/ui"
            xmlns:xs="http://www.w3.org/2001/XMLSchema"
            xmlns:p="http://v8.1c.ru/8.1/data/ui/style">
            <Attributes><ConditionalAppearance>
            <s:filter><s:right t:type="xs:string">style:JustText</s:right></s:filter>
            <c:value t:type="ui:Color">p:Accent</c:value>
            </ConditionalAppearance></Attributes></Form>"#;
        let native = form
            .replace("xmlns:p=", "xmlns:style=")
            .replace("p:Accent", "style:Accent");
        assert!(equivalent(form.as_bytes(), native.as_bytes()));
        assert!(!equivalent(
            form.as_bytes(),
            native.replace("JustText", "JustText ").as_bytes()
        ));
        let web = form
            .replace("xmlns:p=", "xmlns:style=")
            .replace("/ui/style", "/ui/colors/web")
            .replace("p:Accent", "style:Red");
        let canonical = web
            .replace("xmlns:style=", "xmlns:web=")
            .replace("style:Red", "web:Red");
        assert!(equivalent(web.as_bytes(), canonical.as_bytes()));
        assert!(!equivalent(web.as_bytes(), native.as_bytes()));

        let two = form.replace(
            "p:Accent",
            "p:Accent</c:value><c:value t:type=\"ui:Color\">{value}",
        );
        let moved = form.replace(
            "p:Accent",
            "{value}</c:value><c:value t:type=\"ui:Color\">p:Accent",
        );
        assert!(!equivalent(two.as_bytes(), moved.as_bytes()));
    }

    #[test]
    fn reordered_form_properties_keep_typed_values_on_their_own_elements() {
        let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.21"
            xmlns:c="http://v8.1c.ru/8.1/data-composition-system/core"
            xmlns:s="http://v8.1c.ru/8.1/data-composition-system/settings"
            xmlns:t="http://www.w3.org/2001/XMLSchema-instance"
            xmlns:ui="http://v8.1c.ru/8.1/data/ui"
            xmlns:xs="http://www.w3.org/2001/XMLSchema"
            xmlns:p="http://v8.1c.ru/8.1/data/ui/style">
            <AutoTitle>false</AutoTitle><Attributes><ConditionalAppearance>
            <s:filter><s:left t:type="xs:string">A</s:left><s:right t:type="xs:string">B</s:right></s:filter>
            <c:value t:type="ui:Color">p:Accent</c:value>
            </ConditionalAppearance></Attributes></Form>"#;
        let native = form
            .replace("xmlns:p=", "xmlns:style=")
            .replace("p:Accent", "style:Accent");
        let moved = native
            .replace("<AutoTitle>false</AutoTitle>", "")
            .replace("</Form>", "<AutoTitle>false</AutoTitle></Form>");
        assert!(equivalent(form.as_bytes(), moved.as_bytes()));
        let swapped = native
            .replace("s:left", "s:temp")
            .replace("s:right", "s:left")
            .replace("s:temp", "s:right");
        assert!(!equivalent(form.as_bytes(), swapped.as_bytes()));
    }

    #[test]
    fn appearance_aliases_compare_only_in_typed_color_and_font_values() {
        let form = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform"
              xmlns:c="http://v8.1c.ru/8.1/data-composition-system/core"
              xmlns:t="http://www.w3.org/2001/XMLSchema-instance"
              xmlns:ui="http://v8.1c.ru/8.1/data/ui">
            <Attributes><ConditionalAppearance xmlns:p="http://v8.1c.ru/8.1/data/ui/style">
              <c:value t:type="ui:Color">p:Accent</c:value>
              <c:value ref='p:Body' t:type="ui:Font"/>
              <c:value t:type="ui:Color" xmlns:p="http://v8.1c.ru/8.1/data/ui/colors/web">p:Red</c:value>
              <c:value t:type="ui:Font" ref="p:Caption"/>
              <c:value t:type="ui:HorizontalAlign">style:Literal</c:value>
            </ConditionalAppearance></Attributes></Form>"#;
        let names = references(form)
            .unwrap()
            .into_iter()
            .map(|r| r.name)
            .collect::<Vec<_>>();
        assert_eq!(names, ["Accent", "Body", "Caption"]);
        let body = settings_body(&form_section(form.as_bytes()).unwrap());
        assert!(body.starts_with("<conditionalAppearance xmlns:p="));
        let simple = form.replace(
            "xmlns:p=\"http://v8.1c.ru/8.1/data/ui/colors/web\">p:Red",
            ">Red",
        );
        let other = simple
            .replace("xmlns:p=", "xmlns:s=")
            .replace(">p:", ">s:")
            .replace("='p:", "='s:")
            .replace("=\"p:", "=\"s:");
        assert!(equivalent(simple.as_bytes(), other.as_bytes()));
        for changed in ["Accent", "Body", "Literal"] {
            assert!(!equivalent(
                simple.as_bytes(),
                other.replace(changed, "Changed").as_bytes()
            ));
        }
    }
}
