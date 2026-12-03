//! Extract literal indexed text from a native stored Help HTML page.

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

pub fn extract(_page: &[u8]) -> Result<HelpSearchText, HelpSearchTextError> {
    Err(HelpSearchTextError(
        "HelpSearch HTML extraction not built".into(),
    ))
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
        let result=extract(b"<html><head><meta content=\"ignored\"/></head><body><p title=\"hidden\">l&#101;ft&nbsp;right &alpha; &#x4E2D;</p><!--hidden--></body></html>").unwrap();
        assert_eq!(result.literals, ["left", "right", "\u{03b1}", "\u{4e2d}"]);
    }
}
