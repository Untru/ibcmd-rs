//! Serialization of the measured complete HTML documents stored in Help rows.

use quick_xml::{Reader, escape, events::Event};

use super::HelpFile;

const BOM: &str = "\u{feff}";
const DEFAULT_DOCTYPE: &str = "<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 4.0 Transitional//EN\">";
const SHORT_DOCTYPE: &str = "<!DOCTYPE html>";

pub(super) fn canonicalize(page: Vec<u8>, files: &[HelpFile]) -> Vec<u8> {
    std::str::from_utf8(&page)
        .ok()
        .and_then(|page| serialize_document(page, files))
        .map_or(page, String::into_bytes)
}

fn serialize_document(page: &str, files: &[HelpFile]) -> Option<String> {
    let source = page.strip_prefix(BOM).unwrap_or(page);
    // The native serializer's own output retains its historical layout.
    if page.starts_with(BOM) && source.starts_with("<!DOCTYPE ") {
        return None;
    }
    let source = source.trim();
    let (doctype, mut source) = if source
        .get(..SHORT_DOCTYPE.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(SHORT_DOCTYPE))
    {
        (SHORT_DOCTYPE, source[SHORT_DOCTYPE.len()..].trim_start())
    } else {
        (DEFAULT_DOCTYPE, source)
    };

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
                    let key = std::str::from_utf8(attribute.key.into_inner())
                        .ok()?
                        .to_ascii_lowercase();
                    let raw = std::str::from_utf8(&attribute.value).ok()?;
                    let value = escape::unescape(raw).ok()?;
                    out.push(' ');
                    out.push_str(&key);
                    out.push_str("=\"");
                    if name == "img"
                        && key == "src"
                        && let Some(local) = local_attachment(&value, files)
                    {
                        out.push_str("_files/");
                        out.push_str(&escape::escape(local));
                    } else {
                        out.push_str(&escape::escape(value));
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
                if !(elements.as_slice() == ["html"] && text.trim().is_empty()) {
                    out.push_str(text);
                }
            }
            Event::Comment(_) | Event::GeneralRef(_) => out.push_str(source.get(start..end)?),
            Event::Eof => return (has_html && has_body && elements.is_empty()).then_some(out),
            _ => return None,
        }
    }
}

fn local_attachment<'a>(url: &'a str, files: &[HelpFile]) -> Option<&'a str> {
    let relative = url.strip_prefix('/').unwrap_or(url);
    let (folder, suffix) = relative.split_once('/')?;
    let file = suffix.split(['?', '#']).next()?;
    // Rewrite the folder of a known attachment. Keep the physical spelling
    // used by the link, which may have a trailing dot Windows removes on disk.
    (folder.ends_with("_files")
        && !folder.contains([':', '\\'])
        && files.iter().any(|entry| entry.stored_name == file))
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
        let actual = canonicalize(input.to_vec(), &[]);
        assert_eq!(actual, expected.as_bytes());
        assert_eq!(canonicalize(actual, &[]), expected.as_bytes());
    }
}
