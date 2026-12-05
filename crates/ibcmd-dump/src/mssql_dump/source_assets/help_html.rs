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
    let mut elements = Vec::new();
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
                has_body |= name == "body" && elements.as_slice() == ["html"];
                out.push('<');
                out.push_str(&name);
                for attribute in tag.html_attributes() {
                    let attribute = attribute.ok()?;
                    let source_key = std::str::from_utf8(attribute.key.into_inner()).ok()?;
                    let key = source_key.to_ascii_lowercase();
                    let raw = std::str::from_utf8(&attribute.value).ok()?;
                    let boolean = matches!(
                        (name.as_str(), key.as_str()),
                        ("input", "disabled" | "checked") | ("option", "selected")
                    );
                    let value = if boolean && raw.is_empty() {
                        // quick-xml borrows the key from the tag for both bare
                        // attributes and attributes with an explicit value.
                        let end =
                            source_key.as_ptr().addr() - tag.as_ptr().addr() + source_key.len();
                        let bare = !std::str::from_utf8(tag.get(end..)?)
                            .ok()?
                            .trim_start()
                            .starts_with('=');
                        if bare { key.as_str() } else { raw }.into()
                    } else {
                        escape::unescape_with(raw, html_entity).ok()?
                    };
                    out.push(' ');
                    out.push_str(&key);
                    out.push_str("=\"");
                    if name == "img"
                        && key == "src"
                        && let Some(local) = local_attachment(&value, &has_attachment)
                    {
                        out.push_str("_files/");
                        write_attribute_value(&mut out, local);
                    } else {
                        write_attribute_value(&mut out, &value);
                    }
                    out.push('"');
                }
                out.push('>');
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
                    "hr" | "img" | "input" | "meta" => write_close(&mut out, &name),
                    _ if matches!(event, Event::Empty(_)) => write_close(&mut out, &name),
                    _ => elements.push(name),
                }
            }
            Event::End(tag) => {
                let name = std::str::from_utf8(tag.name().into_inner())
                    .ok()?
                    .to_ascii_lowercase();
                if matches!(name.as_str(), "br" | "hr" | "img" | "input" | "meta") {
                    continue;
                }
                if elements.pop().as_deref() != Some(&name) {
                    return None;
                }
                write_close(&mut out, &name);
            }
            Event::Text(_) => {
                let text = source.get(start..end)?;
                if !(text.trim().is_empty()
                    && (elements.is_empty() || elements.as_slice() == ["html"]))
                {
                    out.push_str(&escape::partial_escape(text));
                }
            }
            Event::Comment(_) => out.push_str(source.get(start..end)?),
            Event::GeneralRef(_) => {
                let raw = source.get(start..end)?;
                match escape::unescape_with(raw, html_entity) {
                    Ok(value) => out.push_str(&escape::partial_escape(value)),
                    Err(_) => out.push_str(raw),
                }
            }
            Event::Eof => return (has_html && has_body && elements.is_empty()).then_some(out),
            _ => return None,
        }
    }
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
}
