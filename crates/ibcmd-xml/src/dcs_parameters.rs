//! Script-variant spelling of built-in data-composition parameter names.

use crate::dcs_schema::DcsInnerSchemaError;
use crate::{AttributeKind, XmlElement, XmlNode, XmlReader};
use ibcmd_schema::metadata_record_upgrades::ConfigurationScriptVariant;
use quick_xml::{
    NsReader,
    events::Event,
    name::{QName as RawQName, ResolveResult},
};

const CORE: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/core";
const SCHEMA: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/schema";
const SETTINGS: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/settings";
const AREA: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/area-template";
const XSI: &[u8] = b"http://www.w3.org/2001/XMLSchema-instance";
const DATA_UI: &[u8] = b"http://v8.1c.ru/8.1/data/ui";
const MD_CLASSES: &str = "http://v8.1c.ru/8.3/MDClasses";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ImportSourceContext {
    pub script_variant: ConfigurationScriptVariant,
    pub xml_2_21: bool,
}

/// The measured native configuration spelling. Only the canonical metadata
/// root and an unambiguous direct ScriptVariant property authorize rewriting
/// a source DCS key; another namespace or an absent/duplicate property does
/// not.
pub fn configuration_import_context(source: &[u8]) -> Option<ImportSourceContext> {
    fn namespace(element: &XmlElement) -> Option<&str> {
        element.attributes().iter().find_map(|attr| {
            matches!(attr.kind(), AttributeKind::Namespace(None)).then(|| attr.value())
        })
    }
    fn unique_child<'a>(element: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
        let mut matches = element.children().iter().filter_map(|node| match node {
            XmlNode::Element(e) if e.name().raw() == name => Some(e),
            _ => None,
        });
        let child = matches.next()?;
        (matches.next().is_none() && namespace(child).is_none()).then_some(child)
    }
    let document = XmlReader::from_slice(source).ok()?;
    let root = document.root();
    if root.name().raw() != "MetaDataObject"
        || namespace(root) != Some(MD_CLASSES)
        || root
            .children()
            .iter()
            .filter(|node| matches!(node, XmlNode::Element(_)))
            .count()
            != 1
    {
        return None;
    }
    let version = root
        .attributes()
        .iter()
        .find_map(|attr| match attr.kind() {
            AttributeKind::Ordinary(name) if name.raw() == "version" => Some(attr.value()),
            _ => None,
        })?;
    let xml_2_21 = match version {
        "2.20" => false,
        "2.21" => true,
        _ => return None,
    };
    let config = unique_child(root, ibcmd_schema::metadata_kind::CONFIGURATION_KIND)?;
    let properties = unique_child(config, "Properties")?;
    let script = unique_child(properties, "ScriptVariant")?;
    if !script.attributes().is_empty() {
        return None;
    }
    let [XmlNode::Text(text)] = script.children() else {
        return None;
    };
    let script_variant = [
        ConfigurationScriptVariant::English,
        ConfigurationScriptVariant::Russian,
    ]
    .into_iter()
    .find(|variant| text.value() == variant.metadata_name())?;
    Some(ImportSourceContext {
        script_variant,
        xml_2_21,
    })
}

/// Normalize only the expected source before comparing it with the staged
/// export: native import localizes standard keys to the configuration's
/// ScriptVariant, and the current 2.21 writer canonicalizes the evidenced
/// empty appearance Picture value. No other element/property is exempt.
pub fn normalize_native_schema_import(
    source: &[u8],
    context: ImportSourceContext,
    readable_empty_picture: bool,
) -> Result<Vec<u8>, DcsInnerSchemaError> {
    let spelling = match context.script_variant {
        ConfigurationScriptVariant::English => ibcmd_schema::dcs_parameter_names::english_name,
        ConfigurationScriptVariant::Russian => ibcmd_schema::dcs_parameter_names::storage_name,
    };
    with_parameter_names(
        source,
        spelling,
        context.xml_2_21 && readable_empty_picture,
        true,
    )
}

/// Applies the English script variant to standard appearance, output and input
/// parameter keys. User data parameters and all surrounding bytes are retained.
/// The caller determines the script variant from the configuration root record.
pub fn with_english_parameter_names(source: &[u8]) -> Result<Vec<u8>, DcsInnerSchemaError> {
    with_parameter_names(
        source,
        ibcmd_schema::dcs_parameter_names::english_name,
        false,
        false,
    )
}

/// The storage spelling of standard keys in a freshly imported DCS schema.
/// Native 8.3.27.2214 and 8.5.1.1529 both store the Russian spelling,
/// independently of the configuration's ScriptVariant and locale.
pub fn with_storage_parameter_names(source: &[u8]) -> Result<Vec<u8>, DcsInnerSchemaError> {
    with_parameter_names(
        source,
        ibcmd_schema::dcs_parameter_names::storage_name,
        false,
        false,
    )
}

fn with_parameter_names(
    source: &[u8],
    spelling: fn(&str) -> Option<&'static str>,
    readable_empty_picture: bool,
    require_schema_root: bool,
) -> Result<Vec<u8>, DcsInnerSchemaError> {
    // quick-xml positions are relative to its input after BOM detection.
    // Strip it explicitly so replacement spans use the original byte offsets.
    let body = source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source);
    let offset = source.len() - body.len();
    let mut reader = NsReader::from_reader(body);
    let mut stack = Vec::<(Vec<u8>, Vec<u8>)>::new();
    let mut candidate = None;
    let mut picture_item_depth = None;
    let mut root_seen = false;
    let mut replacements = Vec::new();
    let mut events = 0;
    loop {
        let before = offset + reader.buffer_position() as usize;
        let event = reader
            .read_event()
            .map_err(|error| DcsInnerSchemaError::Malformed(error.to_string()))?;
        events += 1;
        if events > 1_000_000 {
            return Err(malformed("DCS parameter-name event limit"));
        }
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(element) | Event::Empty(element) => {
                if candidate.is_some() {
                    return Err(malformed("DCS standard parameter contains an element"));
                }
                let (namespace, local) = reader.resolve_element(element.name());
                let namespace = match namespace {
                    ResolveResult::Bound(namespace) => namespace.as_ref().to_vec(),
                    ResolveResult::Unbound => Vec::new(),
                    ResolveResult::Unknown(_) => {
                        return Err(malformed("unbound DCS parameter-name namespace"));
                    }
                };
                if require_schema_root && stack.is_empty() {
                    if root_seen
                        || namespace != SCHEMA
                        || local.as_ref() != b"DataCompositionSchema"
                    {
                        return Err(malformed("expected one DCS schema root"));
                    }
                    root_seen = true;
                }
                let is_key = namespace == CORE
                    && local.as_ref() == b"parameter"
                    && matches!(stack.as_slice(), [.., container, item] if item.0 == CORE && item.1 == b"item" && standard_container(container));
                // Empty elements have no name text to translate.
                if empty {
                    if readable_empty_picture
                        && picture_item_depth == Some(stack.len())
                        && namespace == CORE
                        && local.as_ref() == b"value"
                        && is_empty_stored_picture(&reader, &element)?
                    {
                        replacements.push((
                            before,
                            offset + reader.buffer_position() as usize,
                            ibcmd_schema::dcs_picture_values::empty_readable_value(stack.len() + 1)
                                .trim_end_matches("\r\n")
                                .to_owned(),
                        ));
                    }
                    continue;
                }
                if is_key {
                    candidate = Some(offset + reader.buffer_position() as usize);
                }
                stack.push((namespace, local.as_ref().to_vec()));
                if stack.len() > 256 {
                    return Err(malformed("DCS parameter-name depth limit"));
                }
            }
            Event::End(_) => {
                if let Some(start) = candidate.take() {
                    let raw = std::str::from_utf8(&source[start..before])
                        .map_err(|_| malformed("DCS parameter name is not UTF-8"))?;
                    let name = quick_xml::escape::unescape(raw)
                        .map_err(|error| DcsInnerSchemaError::Malformed(error.to_string()))?;
                    if let Some(localized) = spelling(&name) {
                        replacements.push((start, before, localized.to_owned()));
                    }
                    if readable_empty_picture
                        && matches!(stack.as_slice(), [.., container, _, _] if appearance_container(container))
                    {
                        picture_item_depth =
                            ibcmd_schema::dcs_parameter_names::is_picture_key(&name)
                                .then_some(stack.len() - 1);
                    }
                }
                if picture_item_depth == Some(stack.len()) {
                    picture_item_depth = None;
                }
                stack
                    .pop()
                    .ok_or_else(|| malformed("unexpected DCS parameter-name closing element"))?;
            }
            Event::Eof => break,
            Event::Text(_) | Event::GeneralRef(_) => {}
            _ if candidate.is_some() => {
                return Err(malformed("unsupported content in DCS standard parameter"));
            }
            _ => {}
        }
    }
    if !stack.is_empty() || (require_schema_root && !root_seen) {
        return Err(malformed("unclosed DCS parameter-name element"));
    }
    let mut output = Vec::with_capacity(source.len());
    let mut copied = 0;
    for (start, end, name) in replacements {
        output.extend_from_slice(&source[copied..start]);
        output.extend_from_slice(name.as_bytes());
        copied = end;
    }
    output.extend_from_slice(&source[copied..]);
    Ok(output)
}

fn standard_container(container: &(Vec<u8>, Vec<u8>)) -> bool {
    let (namespace, local) = container;
    appearance_container(container)
        || (namespace == SCHEMA && local == b"inputParameters")
        || (namespace == SETTINGS && local == b"outputParameters")
}

fn appearance_container(container: &(Vec<u8>, Vec<u8>)) -> bool {
    let (namespace, local) = container;
    matches!(namespace.as_slice(), SCHEMA | SETTINGS | AREA) && local == b"appearance"
}

fn is_empty_stored_picture(
    reader: &NsReader<&[u8]>,
    element: &quick_xml::events::BytesStart<'_>,
) -> Result<bool, DcsInnerSchemaError> {
    // The measured native source uses this readable core element spelling.
    // Its actual URI, the xsi:type attribute URI and the QName value's URI
    // are each checked; a bare or different namespace is not equivalent.
    if element.name().as_ref() != ibcmd_schema::dcs_picture_values::VALUE_TAG.as_bytes() {
        return Ok(false);
    }
    let attrs = element
        .attributes()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| malformed(&error.to_string()))?;
    let [attr] = attrs.as_slice() else {
        return Ok(false);
    };
    let (namespace, local) = reader.resolve_attribute(attr.key);
    if !matches!(namespace, ResolveResult::Bound(ns) if ns.as_ref() == XSI)
        || local.as_ref() != b"type"
    {
        return Ok(false);
    }
    // The replacement's native lexical xsi prefix has to stay bound too.
    if !matches!(reader.resolve_attribute(RawQName(b"xsi:type")).0, ResolveResult::Bound(ns) if ns.as_ref() == XSI)
    {
        return Ok(false);
    }
    let name = attr
        .decode_and_unescape_value(reader.decoder())
        .map_err(|error| malformed(&error.to_string()))?;
    let (namespace, local) = reader.resolve_element(RawQName(name.as_bytes()));
    Ok(
        matches!(namespace, ResolveResult::Bound(ns) if ns.as_ref() == DATA_UI)
            && local.as_ref() == b"Picture",
    )
}

fn malformed(message: &str) -> DcsInnerSchemaError {
    DcsInnerSchemaError::Malformed(message.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_keys_change_without_touching_values_or_user_names() {
        let source = format!(
            "<schema xmlns=\"{}\" xmlns:c=\"{}\" xmlns:s=\"{}\"><appearance><c:item><c:parameter>ЦветФона</c:parameter><c:value>ЦветФона</c:value></c:item></appearance><inputParameters><c:item><c:parameter>ФормаВыбора</c:parameter></c:item></inputParameters><s:outputParameters><c:item><c:parameter>Заголовок</c:parameter></c:item></s:outputParameters><s:dataParameters><c:item><c:parameter>Заголовок</c:parameter></c:item></s:dataParameters><appearance><c:item><c:parameter>CustomName</c:parameter></c:item></appearance></schema>",
            String::from_utf8_lossy(SCHEMA),
            String::from_utf8_lossy(CORE),
            String::from_utf8_lossy(SETTINGS)
        );
        let expected = source
            .replacen(
                "<c:parameter>ЦветФона</c:parameter>",
                "<c:parameter>BackColor</c:parameter>",
                1,
            )
            .replacen(
                "<c:parameter>ФормаВыбора</c:parameter>",
                "<c:parameter>ChoiceForm</c:parameter>",
                1,
            )
            .replacen(
                "<c:parameter>Заголовок</c:parameter>",
                "<c:parameter>Title</c:parameter>",
                1,
            );
        assert_eq!(
            with_english_parameter_names(source.as_bytes()).unwrap(),
            expected.as_bytes()
        );
    }

    #[test]
    fn bom_offsets_preserve_the_complete_utf8_document() {
        let source = format!(
            "\u{feff}<appearance xmlns=\"{}\" xmlns:c=\"{}\"><c:item><c:parameter>Заголовок</c:parameter></c:item></appearance>",
            String::from_utf8_lossy(SCHEMA),
            String::from_utf8_lossy(CORE)
        );
        let expected = source.replace("Заголовок", "Title");
        assert_eq!(
            with_english_parameter_names(source.as_bytes()).unwrap(),
            expected.as_bytes()
        );
    }

    #[test]
    fn namespace_identity_controls_standard_context() {
        let source = format!(
            "<s:root xmlns:s=\"{}\" xmlns=\"{}\" xmlns:other=\"urn:other\"><s:appearance><item><parameter>ЦветФона</parameter></item></s:appearance><other:appearance><item><parameter>ЦветФона</parameter></item></other:appearance><s:appearance><other:item><parameter>ЦветФона</parameter></other:item></s:appearance><s:appearance><item><other:parameter>ЦветФона</other:parameter></item></s:appearance></s:root>",
            String::from_utf8_lossy(SCHEMA),
            String::from_utf8_lossy(CORE)
        );
        let expected = source.replacen(
            "<parameter>ЦветФона</parameter>",
            "<parameter>BackColor</parameter>",
            1,
        );
        assert_eq!(
            with_english_parameter_names(source.as_bytes()).unwrap(),
            expected.as_bytes()
        );
    }

    #[test]
    fn storage_names_are_qualified_and_values_remain_unchanged() {
        let source = format!(
            "\u{feff}<schema xmlns=\"{}\" xmlns:c=\"{}\" xmlns:s=\"{}\" xmlns:o=\"urn:other\"><appearance><c:item><c:parameter>BackColor</c:parameter><c:value>BackColor</c:value></c:item></appearance><inputParameters><c:item><c:parameter>ChoiceForm</c:parameter></c:item></inputParameters><s:outputParameters><c:item><c:parameter>Title</c:parameter></c:item></s:outputParameters><s:dataParameters><c:item><c:parameter>Title</c:parameter></c:item></s:dataParameters><appearance><c:item><c:parameter>CustomName</c:parameter></c:item></appearance><o:appearance><c:item><c:parameter>BackColor</c:parameter></c:item></o:appearance></schema>",
            String::from_utf8_lossy(SCHEMA),
            String::from_utf8_lossy(CORE),
            String::from_utf8_lossy(SETTINGS)
        );
        let expected = source
            .replacen(
                "<c:parameter>BackColor</c:parameter>",
                "<c:parameter>ЦветФона</c:parameter>",
                1,
            )
            .replacen(
                "<c:parameter>ChoiceForm</c:parameter>",
                "<c:parameter>ФормаВыбора</c:parameter>",
                1,
            )
            .replacen(
                "<c:parameter>Title</c:parameter>",
                "<c:parameter>Заголовок</c:parameter>",
                1,
            );
        let storage = with_storage_parameter_names(source.as_bytes()).unwrap();
        assert_eq!(storage, expected.as_bytes());
        assert_eq!(with_storage_parameter_names(&storage).unwrap(), storage);
        assert_eq!(
            with_english_parameter_names(&storage).unwrap(),
            source.as_bytes()
        );
    }

    #[test]
    fn import_context_requires_the_native_configuration_property() {
        let source = concat!(
            "<MetaDataObject xmlns=\"http://v8.1c.ru/8.3/MDClasses\" version=\"2.21\">",
            "<Configuration><Properties><ScriptVariant>Russian</ScriptVariant></Properties></Configuration></MetaDataObject>"
        );
        let context = configuration_import_context(source.as_bytes()).unwrap();
        assert_eq!(
            context,
            ImportSourceContext {
                script_variant: ConfigurationScriptVariant::Russian,
                xml_2_21: true
            }
        );
        for invalid in [
            source.replace("Russian", "Unknown"),
            source.replace("<ScriptVariant>", "<ScriptVariant xmlns=\"urn:other\">"),
            source.replace(
                "</ScriptVariant>",
                "</ScriptVariant><ScriptVariant>English</ScriptVariant>",
            ),
            source.replace("</Configuration>", "</Configuration><Catalog/>"),
        ] {
            assert!(configuration_import_context(invalid.as_bytes()).is_none());
        }
    }

    #[test]
    fn native_1529_empty_picture_conversion_is_only_for_qualified_appearance_value() {
        let source = format!(
            "<DataCompositionSchema xmlns=\"{}\" xmlns:dcscor=\"{}\" xmlns:xsi=\"{}\" xmlns:v8ui=\"{}\"><appearance><dcscor:item><dcscor:parameter>Picture</dcscor:parameter><dcscor:value xsi:type=\"v8ui:Picture\"/></dcscor:item></appearance></DataCompositionSchema>",
            String::from_utf8_lossy(SCHEMA),
            String::from_utf8_lossy(CORE),
            String::from_utf8_lossy(XSI),
            String::from_utf8_lossy(DATA_UI)
        );
        let context = ImportSourceContext {
            script_variant: ConfigurationScriptVariant::English,
            xml_2_21: true,
        };
        let expected = source.replace(
            "<dcscor:value xsi:type=\"v8ui:Picture\"/>",
            ibcmd_schema::dcs_picture_values::empty_readable_value(4).trim_end_matches("\r\n"),
        );
        assert_eq!(
            normalize_native_schema_import(source.as_bytes(), context, true).unwrap(),
            expected.as_bytes()
        );
        assert_eq!(
            normalize_native_schema_import(source.as_bytes(), context, false).unwrap(),
            source.as_bytes()
        );
        for unchanged in [
            source.replace(">Picture</", ">CustomName</"),
            source.replace("http://v8.1c.ru/8.1/data/ui", "urn:wrong"),
            source.replace(
                "xsi:type=\"v8ui:Picture\"/>",
                "xsi:type=\"v8ui:Picture\" ref=\"v8ui:Named\"/>",
            ),
            source.replace(
                "xsi:type=\"v8ui:Picture\"/>",
                "xsi:type=\"v8ui:Picture\">payload</dcscor:value>",
            ),
        ] {
            assert_eq!(
                normalize_native_schema_import(unchanged.as_bytes(), context, true).unwrap(),
                unchanged.as_bytes()
            );
        }
        assert!(
            normalize_native_schema_import(
                source
                    .replace("DataCompositionSchema", "OtherRoot")
                    .as_bytes(),
                context,
                true
            )
            .is_err()
        );
    }

    #[test]
    fn malformed_or_opaque_standard_key_is_rejected() {
        for value in ["<nested/>", "<![CDATA[ЦветФона]]>"] {
            let source = format!(
                "<appearance xmlns=\"{}\" xmlns:c=\"{}\"><c:item><c:parameter>{value}</c:parameter></c:item></appearance>",
                String::from_utf8_lossy(SCHEMA),
                String::from_utf8_lossy(CORE)
            );
            assert!(with_english_parameter_names(source.as_bytes()).is_err());
        }
    }
}
