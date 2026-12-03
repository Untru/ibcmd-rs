//! Extract literal indexed text from a native stored Help HTML page.
use std::borrow::Cow;

mod markup;
mod references;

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
    let mut remaining = page.strip_prefix('\u{feff}').unwrap_or(&page);
    let mut result = HelpSearchText {
        title: None,
        literals: Vec::new(),
    };
    let mut head = false;
    let mut pending = String::new();
    while !remaining.is_empty() {
        let (fragment, tail) = markup::next(remaining)?;
        remaining = tail;
        match fragment {
            markup::Fragment::Text(text) => {
                let text = references::decode(text);
                // An omitted </head> is implied by ordinary body data.
                if head && !text.bytes().all(markup::space) {
                    head = false;
                }
                if !head {
                    pending.push_str(&text);
                }
            }
            markup::Fragment::Cdata(text) if !head => pending.push_str(text),
            markup::Fragment::Cdata(_) => {}
            markup::Fragment::Boundary => flush_pending(&mut pending, &mut result),
            markup::Fragment::Tag {
                name,
                closing,
                empty,
            } => {
                flush_pending(&mut pending, &mut result);
                let name = name.to_ascii_lowercase();
                let kind = name.as_str();
                if closing {
                    if kind == "head" {
                        head = false;
                    }
                    continue;
                }
                if head && !head_content(kind) {
                    head = false;
                }
                match kind {
                    "head" => head = true,
                    "title" if !empty => {
                        let (text, tail) = markup::raw(remaining, kind)?;
                        remaining = tail;
                        emit(&references::decode(text), true, &mut result);
                    }
                    "script" if !empty => remaining = markup::script(remaining)?,
                    "style" | "iframe" | "noembed" | "noframes" if !empty => {
                        remaining = markup::raw(remaining, kind)?.1;
                    }
                    "template" if !empty => remaining = markup::template(remaining)?,
                    // RCDATA accepts literal markup-shaped text and parses
                    // character references until its own end-tag boundary.
                    "textarea" if !empty => {
                        let (text, tail) = markup::raw(remaining, kind)?;
                        remaining = tail;
                        emit(&references::decode(text), false, &mut result);
                    }
                    "xmp" if !empty => {
                        let (text, tail) = markup::raw(remaining, kind)?;
                        remaining = tail;
                        emit(text, false, &mut result);
                    }
                    "plaintext" => {
                        emit(remaining, false, &mut result);
                        remaining = "";
                    }
                    _ => {}
                }
            }
        }
    }
    flush_pending(&mut pending, &mut result);
    if let Some(title) = &mut result.title {
        *title = title.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
    }
    Ok(result)
}

fn head_content(kind: &str) -> bool {
    matches!(
        kind,
        "html"
            | "head"
            | "base"
            | "basefont"
            | "bgsound"
            | "link"
            | "meta"
            | "title"
            | "noscript"
            | "noframes"
            | "style"
            | "script"
            | "template"
    )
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

fn emit(text: &str, title: bool, result: &mut HelpSearchText) {
    if title {
        result.title.get_or_insert_with(String::new).push_str(text);
    }
    // Native positions count lower-cased lexical words, not HTML bytes or
    // markup. Adjacent text nodes at element boundaries are distinct words.
    let mut token = String::new();
    for character in text.chars() {
        if character.is_alphanumeric() {
            token.extend(character.to_lowercase());
        } else if !token.is_empty() {
            result.literals.push(std::mem::take(&mut token));
        }
    }
    if !token.is_empty() {
        result.literals.push(token);
    }
}

fn flush_pending(pending: &mut String, result: &mut HelpSearchText) {
    emit(pending, false, result);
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

    #[test]
    fn inert_fragments_cannot_change_visible_body_boundaries() {
        let page = concat!(
            "<head><title>Title</title><template><title>Hidden</title>",
            "<template>Nested</template><script>const tag = '</template>';</script>",
            "</template></head><body><iframe>unparsed <script></iframe>",
            "<textarea>visible &amp; <b>text</textarea><p>after</p></body>"
        );
        let result = extract(page.as_bytes()).unwrap();
        assert_eq!(result.title.as_deref(), Some("Title"));
        assert_eq!(result.literals, ["title", "visible", "b", "text", "after"]);
    }

    #[test]
    fn legacy_cdata_preserves_contiguous_text_and_incomplete_tag_is_reported() {
        let result = extract(
            b"<p>pre<![CDATA[fix]]>end</p><script src=http://example/>hidden</script><p>tail</p>",
        )
        .unwrap();
        assert_eq!(result.literals, ["prefixend", "tail"]);
        assert!(extract(b"<p>visible<p title=\"unfinished").is_err());
    }
}
