//! Serialization of the measured complete HTML documents stored in Help rows.

use quick_xml::{Reader, escape, events::Event};

const BOM: &str = "\u{feff}";
const DEFAULT_DOCTYPE: &str = "<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 4.0 Transitional//EN\">";
const SHORT_DOCTYPE: &str = "<!DOCTYPE html>";

pub(super) fn canonicalize(page: Vec<u8>, has_attachment: impl Fn(&str) -> bool) -> Vec<u8> {
    std::str::from_utf8(&page)
        .ok()
        .and_then(|page| serialize_document(page, has_attachment))
        .map_or(page, String::into_bytes)
}

fn serialize_document(page: &str, has_attachment: impl Fn(&str) -> bool) -> Option<String> {
    let source = page.strip_prefix(BOM).unwrap_or(page).trim();
    let explicit_doctype = if source.starts_with(DEFAULT_DOCTYPE) {
        Some(DEFAULT_DOCTYPE)
    } else {
        source
            .get(..SHORT_DOCTYPE.len())
            .filter(|prefix| prefix.eq_ignore_ascii_case(SHORT_DOCTYPE))
            .map(|_| SHORT_DOCTYPE)
    };
    let doctype = explicit_doctype.unwrap_or(DEFAULT_DOCTYPE);
    let mut source = explicit_doctype.map_or(source, |doctype| &source[doctype.len()..]);

    let mut out = String::with_capacity(page.len() + doctype.len());
    out.push_str(BOM);
    out.push_str(doctype);
    let mut elements: Vec<(String, bool)> = Vec::new();
    let mut last_closed: Option<String> = None;
    let mut last_start: Option<String> = None;
    let mut has_html = false;
    let mut has_body = false;
    let mut reader = html_reader(source);
    loop {
        let start = usize::try_from(reader.buffer_position()).ok()?;
        let event = reader.read_event().ok()?;
        let end = usize::try_from(reader.buffer_position()).ok()?;
        match event {
            Event::Start(ref tag) | Event::Empty(ref tag) => {
                let name = std::str::from_utf8(tag.name().into_inner())
                    .ok()?
                    .to_ascii_lowercase();
                if elements.is_empty() {
                    if has_html || name != "html" {
                        return None;
                    }
                    has_html = true;
                }
                // Older help pages omit the end tags HTML allows to omit;
                // the platform's serializer writes them where the start tag
                // ends the open one (`<li>` after `<li>`, `<p>` before a
                // block).
                while elements
                    .last()
                    .is_some_and(|(top, _)| closes_on_start(top, &name))
                {
                    let (top, _) = elements.pop().expect("checked above");
                    write_close(&mut out, &top);
                }
                if let Some(parent) = elements.last_mut() {
                    parent.1 = true;
                }
                has_body |= name == "body" && elements.len() == 1 && elements[0].0 == "html";
                out.push('<');
                out.push_str(&name);
                let mut attributes: Vec<(String, String)> = Vec::new();
                for attribute in tag.html_attributes() {
                    let attribute = attribute.ok()?;
                    let source_key = std::str::from_utf8(attribute.key.into_inner()).ok()?;
                    let key = source_key.to_ascii_lowercase();
                    let raw = std::str::from_utf8(&attribute.value).ok()?;
                    let boolean = matches!(
                        (name.as_str(), key.as_str()),
                        ("input", "disabled" | "checked") | ("option", "selected")
                    );
                    let value: String = if boolean && raw.is_empty() {
                        // quick-xml borrows the key from the tag for both bare
                        // attributes and attributes with an explicit value.
                        let end =
                            source_key.as_ptr().addr() - tag.as_ptr().addr() + source_key.len();
                        let bare = !std::str::from_utf8(tag.get(end..)?)
                            .ok()?
                            .trim_start()
                            .starts_with('=');
                        if bare { key.clone() } else { raw.to_owned() }
                    } else {
                        escape::unescape_with(raw, html_entity).ok()?.into_owned()
                    };
                    attributes.push((key, value));
                }
                // The platform writes the root's namespace declarations in
                // name order (`xmlns:o` before `xmlns:v`) whatever their
                // stored order; every other attribute keeps its position.
                if name == "html" {
                    let mut namespaces: Vec<(String, String)> = attributes
                        .iter()
                        .filter(|(key, _)| key.starts_with("xmlns:"))
                        .cloned()
                        .collect();
                    namespaces.sort_by(|left, right| left.0.cmp(&right.0));
                    namespaces.extend(
                        attributes
                            .into_iter()
                            .filter(|(key, _)| !key.starts_with("xmlns:")),
                    );
                    attributes = namespaces;
                }
                for (key, value) in &attributes {
                    out.push(' ');
                    out.push_str(key);
                    out.push_str("=\"");
                    if name == "img"
                        && key == "src"
                        && let Some(local) = local_attachment(value, &has_attachment)
                    {
                        out.push_str("_files/");
                        write_attribute_value(&mut out, local);
                    } else {
                        write_attribute_value(&mut out, value);
                    }
                    out.push('"');
                }
                out.push('>');
                last_start = Some(name.clone());
                match name.as_str() {
                    "br" => {}
                    "script" | "style" if matches!(event, Event::Start(_)) => {
                        let after_start = source.get(end..)?;
                        let close = format!("</{name}>");
                        let close_at =
                            after_start
                                .as_bytes()
                                .windows(close.len())
                                .position(|candidate| {
                                    candidate.eq_ignore_ascii_case(close.as_bytes())
                                })?;
                        out.push_str(after_start.get(..close_at)?);
                        out.push_str(&close);
                        source = after_start.get(close_at + close.len()..)?;
                        reader = html_reader(source);
                    }
                    "hr" | "img" | "input" | "meta" | "link" | "area" | "base" | "col"
                    | "param" => write_close(&mut out, &name),
                    _ if matches!(event, Event::Empty(_)) => write_close(&mut out, &name),
                    _ => elements.push((name.clone(), false)),
                }
                // Only a whitespace text node that directly follows the
                // close of a list or table is dropped; one inside an element
                // opened after it (`<ul><li>\n<div>`) is kept.
                last_closed = None;
            }
            Event::End(tag) => {
                let name = std::str::from_utf8(tag.name().into_inner())
                    .ok()?
                    .to_ascii_lowercase();
                if matches!(
                    name.as_str(),
                    "br" | "hr"
                        | "img"
                        | "input"
                        | "meta"
                        | "link"
                        | "area"
                        | "base"
                        | "col"
                        | "param"
                ) {
                    continue;
                }
                if let Some(position) = elements.iter().rposition(|(open, _)| *open == name) {
                    while elements.len() > position {
                        let (top, _) = elements.pop().expect("position is in range");
                        write_close(&mut out, &top);
                        last_closed = Some(top);
                    }
                }
                last_start = None;
                // A stray end tag names nothing open: the platform's parser
                // drops it, and so does this serializer.
            }
            Event::Text(_) => {
                let text = source.get(start..end)?;
                let whitespace = text.bytes().all(is_ascii_whitespace);
                let keep = if whitespace {
                    let parent_drops = match elements.last() {
                        Some((parent, has_content)) => {
                            always_drop_whitespace(parent)
                                || (!*has_content && !keep_first_whitespace(parent))
                        }
                        None => true,
                    };
                    let after_break = matches!(last_start.as_deref(), Some("br" | "hr"));
                    !parent_drops
                        && !after_break
                        && !last_closed
                            .as_deref()
                            .is_some_and(trailing_whitespace_dropped_after)
                } else {
                    true
                };
                if keep {
                    out.push_str(&escape::partial_escape(text));
                    if let Some(parent) = elements.last_mut() {
                        parent.1 = true;
                    }
                    last_start = None;
                    last_closed = None;
                }
            }
            Event::Comment(_) => {
                out.push_str(source.get(start..end)?);
                if let Some(parent) = elements.last_mut() {
                    parent.1 = true;
                }
                last_start = None;
                last_closed = None;
            }
            Event::GeneralRef(_) => {
                let raw = source.get(start..end)?;
                match escape::unescape_with(raw, html_entity) {
                    Ok(value) => {
                        let escaped = escape::partial_escape(value);
                        let whitespace = escaped.bytes().all(is_ascii_whitespace);
                        let keep = if whitespace {
                            let parent_drops = match elements.last() {
                                Some((parent, has_content)) => {
                                    always_drop_whitespace(parent)
                                        || (!*has_content && !keep_first_whitespace(parent))
                                }
                                None => true,
                            };
                            let after_break = matches!(last_start.as_deref(), Some("br" | "hr"));
                            !parent_drops
                                && !after_break
                                && !last_closed
                                    .as_deref()
                                    .is_some_and(trailing_whitespace_dropped_after)
                        } else {
                            true
                        };
                        if keep {
                            out.push_str(&escaped);
                            if let Some(parent) = elements.last_mut() {
                                parent.1 = true;
                            }
                            last_start = None;
                            last_closed = None;
                        }
                    }
                    Err(_) => {
                        out.push_str(raw);
                        if let Some(parent) = elements.last_mut() {
                            parent.1 = true;
                        }
                        last_start = None;
                        last_closed = None;
                    }
                }
            }
            Event::Eof => {
                while let Some((top, _)) = elements.pop() {
                    write_close(&mut out, &top);
                }
                return (has_html && has_body).then_some(out);
            }
            _ => return None,
        }
    }
}

/// The start tags HTML lets end the element on top of the stack.
fn closes_on_start(top: &str, new: &str) -> bool {
    match top {
        "p" => matches!(
            new,
            "p" | "div"
                | "ul"
                | "ol"
                | "dl"
                | "table"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "pre"
                | "blockquote"
                | "address"
                | "form"
                | "fieldset"
                | "hr"
                | "menu"
                | "dir"
                | "center"
                | "noscript"
                | "noframes"
                | "li"
                | "dt"
                | "dd"
        ),
        "a" => new == "a",
        "li" => new == "li",
        "dt" | "dd" => matches!(new, "dt" | "dd"),
        "option" => matches!(new, "option" | "optgroup"),
        "thead" | "tbody" | "tfoot" => matches!(new, "thead" | "tbody" | "tfoot"),
        "tr" => matches!(new, "tr" | "thead" | "tbody" | "tfoot"),
        "td" | "th" => matches!(new, "td" | "th" | "tr" | "thead" | "tbody" | "tfoot"),
        _ => false,
    }
}

fn is_ascii_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c')
}

/// A newline directly after a list or table the parser has just closed does
/// not reach the platform's output, while the one after a paragraph does.
fn trailing_whitespace_dropped_after(name: &str) -> bool {
    matches!(
        name,
        "ul" | "ol"
            | "dl"
            | "menu"
            | "dir"
            | "table"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "colgroup"
            | "select"
            | "optgroup"
    )
}

/// Containers whose whitespace the platform never writes: a page's newlines
/// inside `<html>` and `<head>` (after `<meta>`, `<link>`) do not reach the
/// output.
fn always_drop_whitespace(name: &str) -> bool {
    matches!(name, "html" | "head")
}

/// Containers whose leading whitespace is kept: a `<body>`/`<li>`/`<td>`/
/// paragraph starts with the stored newline, while a structural container or
/// an unknown element (an Office `<o:p>`) does not.
fn keep_first_whitespace(name: &str) -> bool {
    matches!(
        name,
        "body"
            | "li"
            | "td"
            | "th"
            | "dd"
            | "dt"
            | "p"
            | "div"
            | "span"
            | "font"
            | "b"
            | "i"
            | "u"
            | "s"
            | "strike"
            | "strong"
            | "em"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "a"
            | "label"
            | "pre"
            | "blockquote"
            | "address"
            | "center"
            | "caption"
            | "form"
            | "fieldset"
            | "noscript"
            | "noframes"
    )
}

pub(super) fn decode_html_attribute_value(value: &str) -> Option<String> {
    escape::unescape_with(value, html_entity)
        .ok()
        .map(std::borrow::Cow::into_owned)
}

fn html_entity(name: &str) -> Option<&'static str> {
    match name {
        "nbsp" => Some("\u{00a0}"),
        "alpha" => Some("α"),
        name => escape::resolve_xml_entity(name),
    }
}

fn local_attachment<'a>(url: &'a str, has_attachment: &impl Fn(&str) -> bool) -> Option<&'a str> {
    let relative = url.strip_prefix('/').unwrap_or(url);
    let (folder, suffix) = relative.split_once('/')?;
    let file = suffix.split(['?', '#']).next()?;
    // Rewrite the folder of a known attachment. Keep the physical spelling
    // used by the link, which may have a trailing dot Windows removes on disk.
    (folder.ends_with("_files") && !folder.contains([':', '\\']) && has_attachment(file))
        .then_some(suffix)
}

fn html_reader(source: &str) -> Reader<&[u8]> {
    let mut reader = Reader::from_str(source);
    let config = reader.config_mut();
    // Void elements may lack an end tag. Track normal element nesting
    // ourselves and leave unmeasured recovery forms as stored.
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    reader
}

fn write_close(out: &mut String, name: &str) {
    out.push_str("</");
    out.push_str(name);
    out.push('>');
}

fn write_attribute_value(out: &mut String, value: &str) {
    for (index, chunk) in value.split('"').enumerate() {
        if index != 0 {
            out.push_str("&quot;");
        }
        out.push_str(&escape::partial_escape(chunk));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_complete_documents_and_preserves_the_native_result() {
        let input = br#"<!doctype html><html>
<body><img src="_files/Pic1."></img><img src="_files/Pic1." /><br/><meta name="foo"/><!-- preserve --></body>
</html>"#;
        let expected = concat!(
            "\u{feff}<!DOCTYPE html><html><body>",
            r#"<img src="_files/Pic1."></img><img src="_files/Pic1."></img>"#,
            r#"<br><meta name="foo"></meta><!-- preserve --></body></html>"#
        );
        let actual = canonicalize(input.to_vec(), |_| false);
        assert_eq!(actual, expected.as_bytes());
        assert_eq!(canonicalize(actual, |_| false), expected.as_bytes());
    }

    #[test]
    fn normalizes_measured_html_attribute_and_character_references() {
        let input = br#"<HTML lang=ru><head><meta charset="UTF-8"><title>x</title></head><body data-a="a>b"><BR><hr /><input disabled><img src=_files/Pic1.><p>A &amp; B &nbsp; &alpha;</p></BODY></HTML>"#;
        let expected = format!(
            "{BOM}{DEFAULT_DOCTYPE}{}",
            concat!(
                r#"<html lang="ru"><head><meta charset="UTF-8"></meta><title>x</title></head><body data-a="a&gt;b"><br><hr></hr><input disabled="disabled"></input><img src="_files/Pic1."></img>"#,
                "<p>A &amp; B \u{00a0} α</p></body></html>"
            )
        );
        assert_eq!(canonicalize(input.to_vec(), |_| false), expected.as_bytes());
    }

    #[test]
    fn normalizes_noncanonical_bom_documents_and_preserves_explicit_empty_attributes() {
        for doctype in [SHORT_DOCTYPE, DEFAULT_DOCTYPE] {
            let input = format!(
                "{BOM}{doctype}{}",
                r#"<HTML><BODY><IMG src="other_files/Pic1."><BR/><input disabled><input disabled=""><input checked><option selected>x</option><a href="https://example.test/O'Reilly?q=&quot;">Hi</a></BODY></HTML>"#
            );
            let expected = format!(
                "{BOM}{doctype}{}",
                r#"<html><body><img src="_files/Pic1."></img><br><input disabled="disabled"></input><input disabled=""></input><input checked="checked"></input><option selected="selected">x</option><a href="https://example.test/O'Reilly?q=&quot;">Hi</a></body></html>"#
            );
            let actual = canonicalize(input.into_bytes(), |name| name == "Pic1.");
            assert_eq!(actual, expected.as_bytes());
            assert_eq!(canonicalize(actual, |_| true), expected.as_bytes());
        }
    }

    #[test]
    fn escapes_text_and_preserves_unmeasured_public_identifiers() {
        let body = "<html><body>5 > 4 &gt; 3</body></html>";
        let input = format!("{BOM}{DEFAULT_DOCTYPE}{body}");
        let expected = format!("{BOM}{DEFAULT_DOCTYPE}<html><body>5 &gt; 4 &gt; 3</body></html>");
        assert_eq!(
            canonicalize(input.into_bytes(), |_| false),
            expected.as_bytes()
        );

        let unmeasured =
            format!("{BOM}<!DOCTYPE html PUBLIC \"-//w3c//dtd html 4.0 transitional//en\">{body}")
                .into_bytes();
        assert_eq!(canonicalize(unmeasured.clone(), |_| false), unmeasured);
    }

    #[test]
    fn keeps_literal_nbsp_in_unknown_containers() {
        let input = "<html><body><o:p>\u{a0}</o:p></body></html>";
        let actual = canonicalize(input.as_bytes().to_vec(), |_| false);
        let text = String::from_utf8(actual).unwrap();
        assert!(text.contains("<o:p>\u{a0}</o:p>"), "{text}");
    }

    #[test]
    fn keeps_content_following_a_closed_list_and_counts_references_as_content() {
        let input = b"<html><body><ul><li>a</li></ul>word&nbsp; <span>next</span><o:p>&nbsp; </o:p></body></html>";
        let expected = format!(
            "{BOM}{DEFAULT_DOCTYPE}{}",
            "<html><body><ul><li>a</li></ul>word\u{a0} <span>next</span><o:p>\u{a0} </o:p></body></html>"
        );
        assert_eq!(canonicalize(input.to_vec(), |_| false), expected.as_bytes());
    }

    #[test]
    fn discarded_whitespace_keeps_the_list_close_state() {
        let input = b"<html><body><ul><li>a</li></ul>\n&#10;\n<p>b</p></body></html>";
        let expected = format!(
            "{BOM}{DEFAULT_DOCTYPE}{}",
            "<html><body><ul><li>a</li></ul><p>b</p></body></html>"
        );
        let once = canonicalize(input.to_vec(), |_| false);
        assert_eq!(once, expected.as_bytes());
        assert_eq!(canonicalize(once, |_| false), expected.as_bytes());
    }

    #[test]
    fn decoded_whitespace_references_follow_the_text_whitespace_policy() {
        let input = b"<html><body><o:p>&#32; </o:p></body></html>";
        let expected = format!("{BOM}{DEFAULT_DOCTYPE}<html><body><o:p></o:p></body></html>");
        let once = canonicalize(input.to_vec(), |_| false);
        assert_eq!(once, expected.as_bytes());
        assert_eq!(canonicalize(once, |_| false), expected.as_bytes());
    }

    #[test]
    fn empty_elements_apply_the_same_implied_closure() {
        let input = b"<html><body><p>a<p/><ul><li>b<li/></ul><p>c<hr/></p></body></html>";
        let expected = format!(
            "{BOM}{DEFAULT_DOCTYPE}{}",
            "<html><body><p>a</p><p></p><ul><li>b</li><li></li></ul><p>c</p><hr></hr></body></html>"
        );
        let once = canonicalize(input.to_vec(), |_| false);
        assert_eq!(once, expected.as_bytes());
        assert_eq!(canonicalize(once, |_| false), expected.as_bytes());
    }

    #[test]
    fn closes_open_table_cells_and_rows_before_the_next_section() {
        let implicit = b"<html><body><table><tbody><tr><td>A<tbody><tr><td>B</table></body></html>";
        let explicit = b"<html><body><table><tbody><tr><td>A</td></tr></tbody><tbody><tr><td>B</td></tr></tbody></table></body></html>";
        let expected = format!(
            "{BOM}{DEFAULT_DOCTYPE}{}",
            "<html><body><table><tbody><tr><td>A</td></tr></tbody><tbody><tr><td>B</td></tr></tbody></table></body></html>"
        );
        assert_eq!(
            canonicalize(implicit.to_vec(), |_| false),
            expected.as_bytes()
        );
        assert_eq!(
            canonicalize(explicit.to_vec(), |_| false),
            expected.as_bytes()
        );
    }

    #[test]
    fn closes_implied_list_items_and_paragraphs_and_drops_list_whitespace() {
        let input = br#"<HTML><HEAD><LINK href="x"></HEAD><BODY><UL>
<LI>a
<LI>b</LI></UL>
<P>x<P>y</BODY></HTML>"#;
        let expected = format!(
            "{BOM}{DEFAULT_DOCTYPE}{}",
            "<html><head><link href=\"x\"></link></head><body><ul><li>a\n</li><li>b</li></ul><p>x</p><p>y</p></body></html>"
        );
        assert_eq!(canonicalize(input.to_vec(), |_| false), expected.as_bytes());
    }
}
