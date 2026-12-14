//! Script-variant spelling of built-in data-composition parameter names.

use crate::dcs_schema::DcsInnerSchemaError;
use quick_xml::{NsReader, events::Event, name::ResolveResult};

const CORE: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/core";
const SCHEMA: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/schema";
const SETTINGS: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/settings";
const AREA: &[u8] = b"http://v8.1c.ru/8.1/data-composition-system/area-template";
const SOURCE_EVENT_LIMIT: usize = 1_000_000;
const SOURCE_DEPTH_LIMIT: usize = 256;

/// Applies the English script variant to standard appearance, output and input
/// parameter keys. User data parameters and all surrounding bytes are retained.
/// The caller determines the script variant from the configuration root record.
pub fn with_english_parameter_names(source: &[u8]) -> Result<Vec<u8>, DcsInnerSchemaError> {
    rewrite_parameter_names(source, true, 0, 0)
}

/// The inverse of [`with_english_parameter_names`]: a legacy body that stores
/// the standard keys in English is written in the Russian script variant.
pub fn with_russian_parameter_names(source: &[u8]) -> Result<Vec<u8>, DcsInnerSchemaError> {
    rewrite_parameter_names(source, false, 0, 0)
}

/// [`with_english_parameter_names`] for a legacy body already wrapped by
/// [`crate::dcs_legacy::upgrade_legacy_direct_schema`]. The generated
/// `settingsVariant` wrapper adds one depth level and at most fourteen XML
/// events: eight structural events (`settingsVariant`, `dcsset:name` + text,
/// `dcsset:presentation` + text, `dcsset:settings`, and two closing tags
/// replacing `defaultSettings`) plus at most six formatting-whitespace text
/// events between the generated tags. Only that bounded wrapper is exempt;
/// the source limits stay unchanged.
pub fn with_english_parameter_names_after_legacy_upgrade(
    source: &[u8],
) -> Result<Vec<u8>, DcsInnerSchemaError> {
    rewrite_parameter_names(source, true, 1, 14)
}

/// [`with_russian_parameter_names`] for a legacy body already wrapped by
/// [`crate::dcs_legacy::upgrade_legacy_direct_schema`].
pub fn with_russian_parameter_names_after_legacy_upgrade(
    source: &[u8],
) -> Result<Vec<u8>, DcsInnerSchemaError> {
    rewrite_parameter_names(source, false, 1, 14)
}

fn rewrite_parameter_names(
    source: &[u8],
    to_english: bool,
    extra_depth: usize,
    extra_events: usize,
) -> Result<Vec<u8>, DcsInnerSchemaError> {
    rewrite_parameter_names_with_limits(
        source,
        to_english,
        SOURCE_DEPTH_LIMIT + extra_depth,
        SOURCE_EVENT_LIMIT + extra_events,
    )
}

enum KeyPiece {
    Content(usize, usize),
    Comment(usize, usize),
}

struct PendingParameterName {
    start: usize,
    pieces: Vec<KeyPiece>,
}

fn rewrite_parameter_names_with_limits(
    source: &[u8],
    to_english: bool,
    max_depth: usize,
    max_events: usize,
) -> Result<Vec<u8>, DcsInnerSchemaError> {
    // quick-xml positions are relative to its input after BOM detection.
    // Strip it explicitly so replacement spans use the original byte offsets.
    let body = source.strip_prefix(b"\xef\xbb\xbf").unwrap_or(source);
    let offset = source.len() - body.len();
    let mut reader = NsReader::from_reader(body);
    let mut stack = Vec::<(Vec<u8>, Vec<u8>)>::new();
    let mut candidate: Option<PendingParameterName> = None;
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut events = 0;
    loop {
        let before = offset + reader.buffer_position() as usize;
        let event = reader
            .read_event()
            .map_err(|error| DcsInnerSchemaError::Malformed(error.to_string()))?;
        let after = offset + reader.buffer_position() as usize;
        events += 1;
        if events > max_events {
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
                let is_key = namespace == CORE
                    && local.as_ref() == b"parameter"
                    && matches!(stack.as_slice(), [.., container, item] if item.0 == CORE && item.1 == b"item" && standard_container(container));
                // Empty elements have no name text to translate.
                if empty {
                    continue;
                }
                if is_key {
                    candidate = Some(PendingParameterName {
                        start: after,
                        pieces: Vec::new(),
                    });
                }
                stack.push((namespace, local.as_ref().to_vec()));
                if stack.len() > max_depth {
                    return Err(malformed("DCS parameter-name depth limit"));
                }
            }
            Event::End(_) => {
                if let Some(pending) = candidate.take() {
                    let mut raw = String::new();
                    for piece in &pending.pieces {
                        if let KeyPiece::Content(piece_start, piece_end) = piece {
                            raw.push_str(
                                std::str::from_utf8(&source[*piece_start..*piece_end])
                                    .map_err(|_| malformed("DCS parameter name is not UTF-8"))?,
                            );
                        }
                    }
                    let name = quick_xml::escape::unescape(&raw)
                        .map_err(|error| DcsInnerSchemaError::Malformed(error.to_string()))?;
                    let translated = if to_english {
                        ibcmd_schema::dcs_parameter_names::english_name(&name)
                    } else {
                        ibcmd_schema::dcs_parameter_names::russian_name(&name)
                    };
                    if let Some(translated) = translated {
                        let mut replacement = String::new();
                        let mut emitted = false;
                        for piece in &pending.pieces {
                            match piece {
                                KeyPiece::Content(_, _) => {
                                    if !emitted {
                                        replacement.push_str(translated);
                                        emitted = true;
                                    }
                                }
                                KeyPiece::Comment(piece_start, piece_end) => {
                                    replacement.push_str(
                                        std::str::from_utf8(&source[*piece_start..*piece_end])
                                            .map_err(|_| {
                                                malformed("DCS parameter-name comment is not UTF-8")
                                            })?,
                                    );
                                }
                            }
                        }
                        replacements.push((pending.start, before, replacement));
                    }
                }
                stack
                    .pop()
                    .ok_or_else(|| malformed("unexpected DCS parameter-name closing element"))?;
            }
            Event::Eof => break,
            Event::Text(_) | Event::GeneralRef(_) => {
                if let Some(candidate) = candidate.as_mut() {
                    candidate.pieces.push(KeyPiece::Content(before, after));
                }
            }
            Event::Comment(_) | Event::PI(_) => {
                if let Some(candidate) = candidate.as_mut() {
                    candidate.pieces.push(KeyPiece::Comment(before, after));
                }
            }
            _ if candidate.is_some() => {
                return Err(malformed("unsupported content in DCS standard parameter"));
            }
            _ => {}
        }
    }
    if !stack.is_empty() {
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
    (matches!(namespace.as_slice(), SCHEMA | SETTINGS | AREA) && local == b"appearance")
        || (namespace == SCHEMA && local == b"inputParameters")
        || (namespace == SETTINGS && local == b"outputParameters")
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
    fn english_keys_take_the_russian_spelling_of_the_same_table() {
        let source = format!(
            "<schema xmlns=\"{}\" xmlns:c=\"{}\" xmlns:s=\"{}\"><appearance><c:item><c:parameter>BackColor</c:parameter><c:value>BackColor</c:value></c:item></appearance><inputParameters><c:item><c:parameter>ChoiceForm</c:parameter></c:item></inputParameters><s:outputParameters><c:item><c:parameter>Title</c:parameter></c:item></s:outputParameters><s:dataParameters><c:item><c:parameter>Title</c:parameter></c:item></s:dataParameters><appearance><c:item><c:parameter>CustomName</c:parameter></c:item></appearance></schema>",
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
        assert_eq!(
            with_russian_parameter_names(source.as_bytes()).unwrap(),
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
    fn comments_inside_a_standard_key_are_preserved() {
        let source = format!(
            "<schema xmlns=\"{}\" xmlns:c=\"{}\" xmlns:s=\"{}\"><s:outputParameters><c:item><c:parameter><!--before-->Title<?keep data?><!--after--></c:parameter></c:item></s:outputParameters></schema>",
            String::from_utf8_lossy(SCHEMA),
            String::from_utf8_lossy(CORE),
            String::from_utf8_lossy(SETTINGS)
        );
        let russian = source.replace("Title", "Заголовок");
        assert_eq!(
            with_russian_parameter_names(source.as_bytes()).unwrap(),
            russian.as_bytes()
        );
        assert_eq!(
            with_english_parameter_names(russian.as_bytes()).unwrap(),
            source.as_bytes()
        );
    }

    #[test]
    fn legacy_wrapper_allows_only_its_generated_depth_and_events() {
        let mut deep = format!(
            "<schema xmlns=\"{}\" xmlns:c=\"{}\" xmlns:s=\"{}\">",
            String::from_utf8_lossy(SCHEMA),
            String::from_utf8_lossy(CORE),
            String::from_utf8_lossy(SETTINGS)
        );
        for _ in 0..253 {
            deep.push_str("<x>");
        }
        deep.push_str("<s:outputParameters><c:item><c:parameter>Title</c:parameter></c:item></s:outputParameters>");
        for _ in 0..253 {
            deep.push_str("</x>");
        }
        deep.push_str("</schema>");
        assert!(with_english_parameter_names(deep.as_bytes()).is_err());
        let translated =
            with_russian_parameter_names_after_legacy_upgrade(deep.as_bytes()).unwrap();
        assert!(
            String::from_utf8(translated)
                .unwrap()
                .contains("<c:parameter>Заголовок</c:parameter>")
        );

        let legacy = format!(
            "<DataCompositionSchema xmlns=\"{}\" xmlns:c=\"{}\" xmlns:s=\"{}\"><defaultSettings><s:outputParameters><c:item><c:parameter>Title</c:parameter></c:item></s:outputParameters></defaultSettings></DataCompositionSchema>",
            String::from_utf8_lossy(SCHEMA),
            String::from_utf8_lossy(CORE),
            String::from_utf8_lossy(SETTINGS)
        );
        let wrapped =
            crate::dcs_legacy::upgrade_legacy_direct_schema(legacy.as_bytes(), "Основной").unwrap();
        let count_events = |bytes: &[u8]| {
            let mut reader = quick_xml::Reader::from_reader(bytes);
            let mut events = 0usize;
            loop {
                match reader.read_event().unwrap() {
                    Event::Eof => break,
                    _ => events += 1,
                }
            }
            events
        };
        let source_events = count_events(legacy.as_bytes());
        let wrapped_events = count_events(&wrapped);
        assert_eq!(wrapped_events, source_events + 14);
        let wrapped_with_eof = wrapped_events + 1;
        assert!(
            rewrite_parameter_names_with_limits(&wrapped, false, 257, wrapped_with_eof).is_ok()
        );
        assert!(
            rewrite_parameter_names_with_limits(&wrapped, false, 257, wrapped_with_eof - 1)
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
