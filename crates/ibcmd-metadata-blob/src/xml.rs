//! A small DOM over a metadata XML: element local names, attributes
//! by local name, direct text. Enough for the kind compilers to read
//! `Properties`, `ChildObjects` and `InternalInfo` without an event loop.

use anyhow::{Context, Result, anyhow, bail};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Element {
    /// Local name (`Type` for `v8:Type`).
    pub name: String,
    /// Namespace prefix as written (`v8` for `v8:Type`), empty when none.
    pub prefix: String,
    /// Attributes by local name (`type` for `xsi:type`), in document order.
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// Concatenated direct text (unescaped).
    pub text: String,
    /// `xmlns:<prefix>="<uri>"` declared on this very element (`""` for a
    /// default `xmlns`), in document order: a QName value such as a web
    /// service's `d6p1:ExchangeFeatures` resolves its prefix here.
    pub namespaces: Vec<(String, String)>,
    /// Resolved namespace URI of the text QName in a `Type` or `TypeSet`
    /// element. This is separate from the lexical declarations: ancestor
    /// namespace bindings must not be copied into the serialized XML.
    pub type_name_namespace: Option<String>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
    /// First direct child with this local name.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|child| child.name == name)
    }
    /// Mutable counterpart of `child` for projecting a descriptor's properties.
    pub fn child_mut(&mut self, name: &str) -> Option<&mut Element> {
        self.children.iter_mut().find(|child| child.name == name)
    }
    /// Every direct child with this local name.
    pub fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }
    /// Absent means no edit. An explicit direct scalar must have one value.
    pub fn explicit_scalar(&self, name: &str) -> Result<Option<&str>> {
        let mut nodes = self.children.iter().filter(|child| child.name == name);
        let Some(node) = nodes.next() else {
            return Ok(None);
        };
        let nil = node.attr("nil").map(str::trim).is_some_and(|value| {
            value == ibcmd_1c_text::xml_bool(true)
                || ibcmd_1c_text::parse_1c_bool_flag(value) == Some(true)
        });
        if nodes.next().is_some() || !node.children.is_empty() || nil || node.text.trim().is_empty()
        {
            bail!("expected one scalar {name}");
        }
        Ok(Some(&node.text))
    }
    /// A descendant by a path of local names (`&["Properties", "Name"]`).
    pub fn path(&self, path: &[&str]) -> Option<&Element> {
        let mut node = self;
        for name in path {
            node = node.child(name)?;
        }
        Some(node)
    }
    /// Direct text of a child, `None` when the child is absent.
    pub fn child_text(&self, name: &str) -> Option<&str> {
        self.child(name).map(|child| child.text.as_str())
    }
    /// `xsi:nil="true"`.
    pub fn is_nil(&self) -> bool {
        self.attr("nil") == Some("true")
    }
    /// `v8:item` pairs of a localized string element (`Synonym`, `ToolTip`, ...):
    /// `(lang, content)` in document order.
    pub fn localized(&self) -> Vec<(String, String)> {
        self.children_named("item")
            .map(|item| {
                (
                    item.child_text("lang").unwrap_or_default().to_string(),
                    item.child_text("content").unwrap_or_default().to_string(),
                )
            })
            .collect()
    }
}

/// A parsed metadata XML: `<MetaDataObject>` and the object element in it.
#[derive(Clone, Debug)]
pub struct MetadataXml {
    pub root: Element,
}

impl MetadataXml {
    /// Line breaks inside a text stay as the file spells them: the platform
    /// stores what the string holds and dumps it byte for byte, so a CR LF it
    /// published came from a stored CR LF. Управление задачами
    /// `Catalogs/узКонфигурации` (a two-line tooltip) loaded back with LF and
    /// dumped 10 bytes short when the reader normalized them.
    /// Descriptor fields that the direct IR reader normalizes are handled
    /// while physical text and explicit character references are distinct.
    pub fn parse(xml: &[u8]) -> Result<Self> {
        let mut root = parse_element_tree_with(xml, LineBreaks::Metadata)?;
        spell_stored_cr_lf(&mut root);
        Ok(Self { root })
    }
    /// The object element (`<Catalog uuid=...>`).
    pub fn object(&self) -> Result<&Element> {
        self.root
            .children
            .first()
            .ok_or_else(|| anyhow!("<MetaDataObject> is empty"))
    }
    /// `version` of `<MetaDataObject>` (`2.20`, `2.21`).
    pub fn version(&self) -> Option<&str> {
        self.root.attr("version")
    }
}

fn split_name(raw: &[u8]) -> (String, String) {
    let raw = String::from_utf8_lossy(raw);
    match raw.split_once(':') {
        Some((prefix, local)) => (local.to_string(), prefix.to_string()),
        None => (raw.into_owned(), String::new()),
    }
}

fn element_from_start(start: &BytesStart<'_>) -> Result<Element> {
    let (name, prefix) = split_name(start.name().as_ref());
    let mut attrs = Vec::new();
    let mut namespaces = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute.context("bad XML attribute")?;
        let (key, key_prefix) = split_name(attribute.key.as_ref());
        if key_prefix == "xmlns" || key == "xmlns" {
            let uri = attribute
                .unescape_value()
                .context("bad XML namespace value")?
                .into_owned();
            let declared = if key_prefix == "xmlns" {
                key
            } else {
                String::new()
            };
            namespaces.push((declared, uri));
            continue;
        }
        let value = attribute
            .unescape_value()
            .context("bad XML attribute value")?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(Element {
        name,
        prefix,
        attrs,
        children: Vec::new(),
        text: String::new(),
        namespaces,
        type_name_namespace: None,
    })
}

/// A CR LF inside a text is a CR the string holds before its LF, which the
/// row spells `\r\r\n`; spelling it so here lets the (idempotent)
/// `native_text` leave it alone while it turns a bare LF into CR LF.
fn spell_stored_cr_lf(element: &mut Element) {
    if element.text.contains("\r\n") {
        element.text = element.text.replace("\r\n", "\r\r\n");
    }
    for child in &mut element.children {
        spell_stored_cr_lf(child);
    }
}

/// Parses a whole document into its root element.
pub fn parse_element_tree(xml: &[u8]) -> Result<Element> {
    parse_element_tree_with(xml, LineBreaks::Xml)
}

/// [`parse_element_tree`] keeping a text's line breaks as the file has them
/// (CR LF stays CR LF): where the platform dumps a CR the string holds.
pub fn parse_element_tree_raw_line_breaks(xml: &[u8]) -> Result<Element> {
    parse_element_tree_with(xml, LineBreaks::Raw)
}

/// Ordered lexical text events from the compact reader. Names are local names;
/// these events support bounded detection, never namespace admission.
pub enum ElementTextEvent<'a> {
    Start(&'a str),
    Text(&'a str),
    End,
}

/// Retains closed and unfinished top-level envelopes for bounded admission before a caller
/// selects one owner. This compact reader remains lenient about document roots;
/// callers admitting a detected profile must validate the original XML strictly.
pub fn parse_element_forest_raw_line_breaks(xml: &[u8]) -> Result<Vec<Element>> {
    parse_element_forest_raw_line_breaks_with_events(xml, |_| {})
}

/// Retains the admission forest while observing semantic text in source order,
/// including descendant text, CDATA and decoded entity references. Unfinished
/// elements stay open in the event stream and are retained in the forest.
pub fn parse_element_forest_raw_line_breaks_with_events(
    xml: &[u8],
    events: impl FnMut(ElementTextEvent<'_>),
) -> Result<Vec<Element>> {
    parse_element_forest_with(xml, LineBreaks::Raw, true, events)
}

#[derive(Clone, Copy)]
enum LineBreaks {
    Xml,
    Raw,
    Metadata,
}

fn parse_element_tree_with(xml: &[u8], breaks: LineBreaks) -> Result<Element> {
    parse_element_forest_with(xml, breaks, false, |_| {})?
        .pop()
        .ok_or_else(|| anyhow!("XML has no root element"))
}

/// Apply XML normalization to physical text only. Character references
/// arrive in their own events and must retain a CR even next to an LF.
fn append_text(stack: &mut [Element], value: &str, breaks: LineBreaks) {
    if let Some((field, parents)) = stack.split_last_mut() {
        if matches!(breaks, LineBreaks::Metadata)
            && value.contains('\r')
            && match parents {
                [_, owner, _] => {
                    ibcmd_schema::metadata_kind::is_descriptor_comment(&owner.name, &field.name)
                }
                // Owned templates use the direct IR localized-text reader
                // outside CFE. Keep the parsed CFE path byte-equivalent.
                _ => {
                    ibcmd_ir::xml_codec::localized_text_owner(parents, &field.name, |p| &p.name)
                        == Some(ibcmd_schema::metadata_kind::TEMPLATE_KIND)
                }
            }
        {
            field.text.push_str(&value.replace("\r\n", "\n"));
        } else {
            field.text.push_str(value);
        }
    }
}

fn parse_element_forest_with(
    xml: &[u8],
    breaks: LineBreaks,
    retain_unfinished: bool,
    mut events: impl FnMut(ElementTextEvent<'_>),
) -> Result<Vec<Element>> {
    let xml = xml.strip_prefix(b"\xef\xbb\xbf").unwrap_or(xml);
    let mut reader = Reader::from_reader(xml);
    let mut buffer = Vec::new();
    let mut stack: Vec<Element> = Vec::new();
    let mut roots = Vec::new();
    loop {
        match reader.read_event_into(&mut buffer) {
            Ok(Event::Start(start)) => {
                let element = element_from_start(&start)?;
                events(ElementTextEvent::Start(&element.name));
                stack.push(element);
            }
            Ok(Event::Empty(start)) => {
                let element = element_from_start(&start)?;
                events(ElementTextEvent::Start(&element.name));
                events(ElementTextEvent::End);
                match stack.last_mut() {
                    Some(parent) => parent.children.push(element),
                    None => roots.push(element),
                }
            }
            Ok(Event::End(_)) => {
                let mut element = stack.pop().ok_or_else(|| anyhow!("unbalanced XML"))?;
                if ibcmd_schema::metadata_storage_facts::type_description_name_member(&element.name)
                    && let Some((prefix, _)) = element.text.trim().split_once(':')
                {
                    element.type_name_namespace = element
                        .namespaces
                        .iter()
                        .chain(
                            stack
                                .iter()
                                .rev()
                                .flat_map(|ancestor| ancestor.namespaces.iter()),
                        )
                        .find(|(name, _)| name == prefix)
                        .map(|(_, uri)| uri.clone());
                }
                events(ElementTextEvent::End);
                match stack.last_mut() {
                    Some(parent) => parent.children.push(element),
                    None => roots.push(element),
                }
            }
            Ok(Event::Text(text)) => {
                if !stack.is_empty() {
                    let value = if matches!(breaks, LineBreaks::Xml) {
                        text.xml_content().context("bad XML text")?
                    } else {
                        text.decode().context("bad XML text")?
                    };
                    let value = quick_xml::escape::unescape(value.as_ref())
                        .context("bad XML text escape")?;
                    events(ElementTextEvent::Text(&value));
                    append_text(&mut stack, &value, breaks);
                }
            }
            Ok(Event::CData(data)) => {
                if !stack.is_empty() {
                    let value = String::from_utf8_lossy(data.as_ref());
                    events(ElementTextEvent::Text(&value));
                    append_text(&mut stack, &value, breaks);
                }
            }
            Ok(Event::GeneralRef(reference)) => {
                if let Some(current) = stack.last_mut() {
                    let name = String::from_utf8_lossy(reference.as_ref()).into_owned();
                    let value = resolve_reference(&name)?;
                    events(ElementTextEvent::Text(&value));
                    current.text.push_str(&value);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(error) => bail!("XML parse error at {}: {error}", reader.error_position()),
        }
        buffer.clear();
    }
    if retain_unfinished {
        // EOF does not make an observed profile disappear. Reconstruct every
        // open ancestor for detection; the admitting caller then rejects the
        // original unfinished document through its strict reader.
        while let Some(element) = stack.pop() {
            match stack.last_mut() {
                Some(parent) => parent.children.push(element),
                None => roots.push(element),
            }
        }
    }
    Ok(roots)
}

fn resolve_reference(name: &str) -> Result<String> {
    Ok(match name {
        "lt" => "<".into(),
        "gt" => ">".into(),
        "amp" => "&".into(),
        "apos" => "'".into(),
        "quot" => "\"".into(),
        _ => {
            let code = if let Some(hex) = name.strip_prefix("#x") {
                u32::from_str_radix(hex, 16)?
            } else if let Some(dec) = name.strip_prefix('#') {
                dec.parse::<u32>()?
            } else {
                bail!("unknown XML entity &{name};");
            };
            char::from_u32(code)
                .ok_or_else(|| anyhow!("bad character reference &{name};"))?
                .to_string()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admission_forest_keeps_every_root_without_changing_legacy_selection() {
        let source = b"<First/><Second/>";
        let roots = parse_element_forest_raw_line_breaks(source).unwrap();
        assert_eq!(
            roots
                .iter()
                .map(|root| root.name.as_str())
                .collect::<Vec<_>>(),
            ["First", "Second"]
        );
        assert_eq!(
            parse_element_tree_raw_line_breaks(source).unwrap().name,
            "Second"
        );
        let unfinished = b"<Closed/><Open><Nested><KeyField>-2";
        let roots = parse_element_forest_raw_line_breaks(unfinished).unwrap();
        assert_eq!(roots.len(), 2);
        assert_eq!(
            roots
                .last()
                .unwrap()
                .path(&["Nested", "KeyField"])
                .unwrap()
                .text,
            "-2"
        );
        assert_eq!(
            parse_element_tree_raw_line_breaks(unfinished).unwrap().name,
            "Closed"
        );
    }

    #[test]
    fn reads_local_names_attributes_text_and_entities() {
        let xml = br#"<?xml version="1.0"?><MetaDataObject xmlns:v8="x" version="2.20"><Constant uuid="u"><Properties><Name>A&amp;B</Name><Synonym><v8:item><v8:lang>ru</v8:lang><v8:content>&#1044;x</v8:content></v8:item></Synonym><MinValue xsi:nil="true"/></Properties></Constant></MetaDataObject>"#;
        let doc = MetadataXml::parse(xml).unwrap();
        assert_eq!(doc.version(), Some("2.20"));
        let object = doc.object().unwrap();
        assert_eq!(object.name, "Constant");
        assert_eq!(object.attr("uuid"), Some("u"));
        let properties = object.child("Properties").unwrap();
        assert_eq!(properties.child_text("Name"), Some("A&B"));
        assert_eq!(
            properties.child("Synonym").unwrap().localized(),
            vec![("ru".into(), "Дx".into())]
        );
        assert!(properties.child("MinValue").unwrap().is_nil());
    }
}
