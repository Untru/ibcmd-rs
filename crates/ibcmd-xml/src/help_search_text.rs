//! Extract literal indexed text from a native stored Help HTML page.
use quick_xml::{Reader, events::Event};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HelpSearchText {
    pub title: Option<String>,
    /// Lower-cased literal tokens in their native positional order. The
    /// linguistic expansion step is separate from HTML text extraction.
    pub literals: Vec<String>,
}

#[derive(Debug)]
pub struct HelpSearchTextError(String);
impl std::fmt::Display for HelpSearchTextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for HelpSearchTextError {}

pub fn extract(page: &[u8]) -> Result<HelpSearchText, HelpSearchTextError> {
    let page = page_text(page)?;
    let mut reader = Reader::from_str(page.strip_prefix('\u{feff}').unwrap_or(&page));
    // Help is HTML, and normal void elements (such as <img>) need not
    // have an XML-style end tag. No document is evaluated or executed.
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_unmatched_ends = true;
    let mut result = HelpSearchText {
        title: None,
        literals: Vec::new(),
    };
    let mut head = false;
    let mut title = false;
    let mut opaque: Option<String> = None;
    let mut pending = String::new();
    loop {
        let event = reader
            .read_event()
            .map_err(|error| problem(error.to_string()))?;
        match event {
            Event::Text(text) if opaque.is_none() && (title || !head) => {
                pending.push_str(&text.decode().map_err(|error| problem(error.to_string()))?);
            }
            Event::CData(text) if opaque.is_none() && (title || !head) => {
                pending.push_str(&text.decode().map_err(|error| problem(error.to_string()))?);
            }
            Event::GeneralRef(reference) if opaque.is_none() && (title || !head) => {
                match reference.resolve_char_ref() {
                    Ok(Some(character)) => pending.push(character),
                    Ok(None) => {
                        let name = reference
                            .decode()
                            .map_err(|error| problem(error.to_string()))?;
                        if let Some(value) = named_entity(&name) {
                            pending.push_str(value);
                        } else {
                            // Unknown named characters remain visible text
                            // in HTML; do not mistake them for markup.
                            pending.push('&');
                            pending.push_str(&name);
                            pending.push(';');
                        }
                    }
                    Err(_) => pending.push('\u{fffd}'),
                }
            }
            Event::Start(tag) => {
                flush(&mut pending, title, &mut result);
                let name = String::from_utf8_lossy(tag.name().as_ref()).to_ascii_lowercase();
                if opaque.is_none() {
                    match name.as_str() {
                        "head" => head = true,
                        "title" => {
                            title = true;
                            result.title.get_or_insert_with(String::new);
                        }
                        "script" | "style" => opaque = Some(name),
                        _ => {}
                    }
                }
            }
            Event::End(tag) => {
                flush(&mut pending, title, &mut result);
                let name = String::from_utf8_lossy(tag.name().as_ref()).to_ascii_lowercase();
                if opaque.as_deref() == Some(name.as_str()) {
                    opaque = None;
                } else if opaque.is_none() {
                    match name.as_str() {
                        "title" => title = false,
                        "head" => head = false,
                        _ => {}
                    }
                }
            }
            Event::Empty(_)
            | Event::Comment(_)
            | Event::DocType(_)
            | Event::Decl(_)
            | Event::PI(_) => flush(&mut pending, title, &mut result),
            Event::Eof => {
                flush(&mut pending, title, &mut result);
                break;
            }
            _ => {}
        }
    }
    if let Some(title) = &mut result.title {
        *title = title.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
    }
    Ok(result)
}

fn problem(message: String) -> HelpSearchTextError {
    HelpSearchTextError(message)
}

fn page_text(page: &[u8]) -> Result<Cow<'_, str>, HelpSearchTextError> {
    if page.starts_with(&[0xff, 0xfe]) || page.starts_with(&[0xfe, 0xff]) {
        let little = page.starts_with(&[0xff, 0xfe]);
        let body = &page[2..];
        if !body.len().is_multiple_of(2) {
            return Err(problem("Help HTML has a partial UTF-16 code unit".into()));
        }
        let words = body
            .chunks_exact(2)
            .map(|pair| {
                if little {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                }
            })
            .collect::<Vec<_>>();
        return String::from_utf16(&words)
            .map(Cow::Owned)
            .map_err(|error| problem(error.to_string()));
    }
    std::str::from_utf8(page)
        .map(Cow::Borrowed)
        .map_err(|error| problem(error.to_string()))
}

fn named_entity(name: &str) -> Option<&'static str> {
    use crate::help_html_entities::HTML_ENTITIES;
    HTML_ENTITIES
        .binary_search_by_key(&name, |(key, _)| *key)
        .ok()
        .map(|index| HTML_ENTITIES[index].1)
}

fn flush(pending: &mut String, title: bool, result: &mut HelpSearchText) {
    if title {
        result
            .title
            .get_or_insert_with(String::new)
            .push_str(pending);
    }
    // Native positions count lower-cased lexical words, not HTML bytes or
    // markup. Adjacent text nodes at element boundaries are distinct words.
    let mut token = String::new();
    for character in pending.chars() {
        if character.is_alphanumeric() {
            token.extend(character.to_lowercase());
        } else if !token.is_empty() {
            result.literals.push(std::mem::take(&mut token));
        }
    }
    if !token.is_empty() {
        result.literals.push(token);
    }
    pending.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_title_and_adjacent_text_fragment_positions() {
        let page = concat!(
            "\u{feff}<!DOCTYPE html><html><head><meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\"></meta>",
            "<title>  Multi\n  title &amp; Entity  </title></head><body>",
            "<p>foo<b>bar</b>baz</p><p>part&amp;word&#160;next</p><span>same</span><span>same</span></body></html>"
        );
        let result = extract(page.as_bytes()).unwrap();
        assert_eq!(result.title.as_deref(), Some("  Multi   title & Entity  "));
        assert_eq!(
            result.literals,
            [
                "multi", "title", "entity", "foo", "bar", "baz", "part", "word", "next", "same",
                "same"
            ]
        );
    }

    #[test]
    fn native_literal_unicode_punctuation_and_title_absence() {
        let html = "<html><head><meta charset=\"utf-8\"/></head><body>Ёж ёлка ЁЛКА running runs ran dogs don&#39;t well-known 42 1.2.3 Straße Äpfel 中 国 foo_bar abc123</body></html>";
        let result = extract(html.as_bytes()).unwrap();
        assert_eq!(result.title, None);
        assert_eq!(
            result.literals,
            [
                "ёж", "ёлка", "ёлка", "running", "runs", "ran", "dogs", "don", "t", "well",
                "known", "42", "1", "2", "3", "straße", "äpfel", "中", "国", "foo", "bar",
                "abc123"
            ]
        );
        assert!(
            extract(b"<html><head></head><body><p></p></body></html>")
                .unwrap()
                .literals
                .is_empty()
        );
    }

    #[test]
    fn html_entities_are_text_not_attribute_or_tag_words() {
        let result=extract(b"<html><head><meta content=\"ignored\"/></head><body><p title=\"hidden\">l&#101;ft&nbsp;right &alpha; &#x4E2D; &eacute;</p><!--hidden--></body></html>").unwrap();
        assert_eq!(
            result.literals,
            ["left", "right", "\u{03b1}", "\u{4e2d}", "\u{e9}"]
        );
    }

    #[test]
    fn utf16_pages_and_nontext_elements_are_not_artificially_rejected() {
        let page = "<html><head><title>Title</title><style>hidden text</style></head><body><script>hidden code</script> Ёлка </body></html>";
        let mut le = vec![0xff, 0xfe];
        le.extend(page.encode_utf16().flat_map(u16::to_le_bytes));
        let mut be = vec![0xfe, 0xff];
        be.extend(page.encode_utf16().flat_map(u16::to_be_bytes));
        for encoded in [le, be] {
            let result = extract(&encoded).unwrap();
            assert_eq!(result.title.as_deref(), Some("Title"));
            assert_eq!(result.literals, ["title", "ёлка"]);
        }
    }

    #[test]
    fn valid_html_head_end_can_be_implicit_and_script_or_style_can_contain_angle_signs() {
        for page in [
            "<html><head><title>Title</title><body>visible text</body></html>",
            "<html><head><title>Title</title><p>visible text</p></html>",
            "<html><head><title>Title</title></head><body><script>if(a < b) { x = 2; }</script>visible text</body></html>",
            "<html><head><title>Title</title><style>a:before { content: '<'; }</STYLE></head><body>visible text</body></html>",
            "<html><head><title>Title</title></head><body><script><!--<script></script>still hidden--></script>visible text</body></html>",
        ] {
            let result = extract(page.as_bytes()).unwrap_or_else(|error| panic!("{page}: {error}"));
            assert_eq!(result.title.as_deref(), Some("Title"), "{page}");
            assert_eq!(result.literals, ["title", "visible", "text"], "{page}");
        }
    }

    #[test]
    fn html_data_and_title_use_html_character_reference_boundaries() {
        let page = "<html><head><title>A < B & C</title></head><body><p title=\"ignored > attribute\">l&#101ft &copycat &notit; &unknown; &amp; tail </p></body></html>";
        let result = extract(page.as_bytes()).unwrap();
        assert_eq!(result.title.as_deref(), Some("A < B & C"));
        assert_eq!(
            result.literals,
            ["a", "b", "c", "left", "cat", "it", "unknown", "tail"]
        );
        let result =
            extract(b"<title>&#x80; &#0; &#xD800; &#x110000; &nbsp; &copy</title>").unwrap();
        assert_eq!(
            result.title.as_deref(),
            Some("\u{20ac} \u{fffd} \u{fffd} \u{fffd} \u{a0} \u{a9}")
        );
    }
}
