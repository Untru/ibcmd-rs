//! The HTML of a help page or an HTML template page as the platform stores
//! it, rebuilt from the page the export wrote.
//!
//! The exporter's `rewrite_help_links` turns the stored page into the file:
//! storage links become readable names, the attachment folder loses its
//! storage prefix and CRLF becomes LF. The Help reader also normalizes
//! supported complete HTML documents. This is the inverse of the link
//! rewrite and checks the stored page against its expected export bytes.
//!
//! Names resolve against the source tree. A link to an object the tree does
//! not have is stored as the file spells it, which is what the platform
//! stores; a name the tree has under another spelling, a common picture it
//! lacks, a standard picture no table names, or any name at all without a
//! tree to look in, refuses the page.

use super::*;

/// The document an object's help is addressed by, and the folder prefix of a
/// help page's attachments: every stored help link of both corpora is
/// `../id<target>/<this>` (1 988 БСП, 10 876 ERP УХ, with or without an
/// anchor after it), and every attachment a help page names is
/// `<this>_files/<name>` (88 ERP УХ).
const HELP_DOCUMENT_ID: &str = "038b5c85-fb1c-4082-9c4c-e69f8928bf3a";
/// The folder prefix of an HTML template page's attachments (43 of 43 ERP УХ).
const HTML_TEMPLATE_DOCUMENT_ID: &str = "8eb4fad1-1fa6-403e-970f-2c12dbb43e23";
/// The second half of a stored picture reference,
/// `../../mdpicture/id<picture>/<this>` (354 БСП, 481 ERP УХ).
const PICTURE_VARIANT_ID: &str = "00000000-0000-0000-0000-000000000000";

/// Which kind of HTML document a page belongs to: it decides the prefix the
/// platform stores on the page's attachment folder.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HtmlPageOwner {
    /// An object's, a form's or the configuration's `Ext/Help`.
    Help,
    /// An `HTMLDocument` template's `Ext/Template`.
    Template,
}

impl HtmlPageOwner {
    const fn document_id(self) -> &'static str {
        match self {
            Self::Help => HELP_DOCUMENT_ID,
            Self::Template => HTML_TEMPLATE_DOCUMENT_ID,
        }
    }
}

/// Checks the final LF that a complete canonical Help document loses on
/// native export. All bytes inside the document must still match.
pub(crate) fn help_html_source_input_equal(source: &[u8], exported: &[u8]) -> bool {
    source.strip_suffix(b"\n") == Some(exported)
        && crate::mssql_dump::normalize_help_html(source.to_vec(), |_| false) == exported
}

/// The bytes the platform stores for a page the export wrote as `page`.
///
/// Only an attribute value is rewritten, and only one spelled exactly the way
/// the exporter spells it: `<Reference>/Help` or `<Reference>/Help#<anchor>` on
/// an `<a>` start tag, `CommonPicture.<Name>` or `StdPicture.<Name>` anywhere,
/// and `_files/<name>`. Everything else -- a raw `../id…` link the platform left
/// unresolved, a `_/Help` it stored literally -- is copied through. A page that
/// is not UTF-8 is stored as it is, which is also how the exporter writes it.
/// A supported complete Help page reads back in its canonical HTML form.
///
/// Measured with `audit-help-writer`: every help and `HTMLDocument` template
/// of БСП (642) and ERP УХ (6 446) is written without a refusal and reads back
/// into the exported files; 642 and 6 423 of the rows are the stored bytes.
pub fn html_page_storage_bytes(
    page: &[u8],
    owner: HtmlPageOwner,
    source: Option<&MetadataSourceContext>,
) -> Result<Vec<u8>> {
    // The set is unknown: every reference the page makes is taken as present,
    // which is what a page that names its own attachments means.
    html_page_storage_bytes_with_attachments(page, owner, source, |_| true)
}

pub(crate) fn html_page_storage_bytes_with_attachments(
    page: &[u8],
    owner: HtmlPageOwner,
    source: Option<&MetadataSourceContext>,
    has_attachment: impl Fn(&str) -> bool,
) -> Result<Vec<u8>> {
    let source = source.map(|source| source as &dyn MetadataSource);
    let Ok(text) = std::str::from_utf8(page) else {
        return Ok(page.to_vec());
    };
    // The names this page resolved, by uuid. The reader's own index is built
    // from the database; for the round-trip check these are the entries that
    // decide what it reads back.
    let mut names = BTreeMap::<String, String>::new();
    let text = text.replace('\n', "\r\n");
    let mut stored = String::with_capacity(text.len() + text.len() / 8);
    let mut offset = 0usize;
    while let Some(relative) = text[offset..].find("=\"") {
        let value_start = offset + relative + 2;
        let Some(value_length) = text[value_start..].find('"') else {
            break;
        };
        let value_end = value_start + value_length;
        stored.push_str(&text[offset..value_start]);
        let value = &text[value_start..value_end];
        match storage_attribute_value(
            &text,
            value_start,
            value,
            owner,
            source,
            &mut names,
            &has_attachment,
        )? {
            Some(rewritten) => stored.push_str(&rewritten),
            None => stored.push_str(value),
        }
        stored.push('"');
        offset = value_end + 1;
    }
    stored.push_str(&text[offset..]);

    let mut read_back = crate::mssql_dump::rewrite_help_links_with_attachments(
        stored.as_bytes(),
        &names,
        &has_attachment,
    );
    let expected;
    let page = if owner == HtmlPageOwner::Help {
        read_back = crate::mssql_dump::normalize_help_html(read_back, &has_attachment);
        expected = crate::mssql_dump::normalize_help_html(page.to_vec(), has_attachment);
        expected.as_slice()
    } else {
        page
    };
    if read_back != page {
        let at = read_back
            .iter()
            .zip(page)
            .position(|(left, right)| left != right)
            .unwrap_or_else(|| read_back.len().min(page.len()));
        let window = |bytes: &[u8]| {
            let start = at.saturating_sub(40).min(bytes.len());
            String::from_utf8_lossy(&bytes[start..(at + 60).min(bytes.len())]).to_string()
        };
        return Err(anyhow!(
            "the exporter would not read the stored page back into this file: at byte {at} it reads `{}` where the file has `{}`",
            window(&read_back),
            window(page)
        ));
    }
    Ok(stored.into_bytes())
}

/// What the platform stores for one attribute value, or `None` when it stores
/// the value as the file spells it.
fn storage_attribute_value(
    text: &str,
    value_start: usize,
    value: &str,
    owner: HtmlPageOwner,
    source: Option<&dyn MetadataSource>,
    names: &mut BTreeMap<String, String>,
    has_attachment: &impl Fn(&str) -> bool,
) -> Result<Option<String>> {
    if let Some(rest) = value.strip_prefix("_files/") {
        let file = rest.split(['?', '#']).next().unwrap_or_default();
        if !has_attachment(file) {
            return Ok(None);
        }
        return Ok(Some(format!("{}_files/{rest}", owner.document_id())));
    }
    // A standard picture is stored by the negative index or the uuid the
    // exporter names it from -- the same two tables, read the other way.
    if value.starts_with("StdPicture.") {
        if let Some(index) = crate::mssql_dump::help_standard_picture_negative_index(value) {
            return Ok(Some(format!("../../mdpicture/idn-{index}")));
        }
        let uuid = ibcmd_1c_vocab::standard_picture_uuid(value)
            .ok_or_else(|| anyhow!("help picture `{value}` names no known standard picture"))?;
        return Ok(Some(format!(
            "../../mdpicture/id{uuid}/{PICTURE_VARIANT_ID}"
        )));
    }
    if value.starts_with("CommonPicture.") {
        // A common picture the tree lacks is stored as written: the
        // Библиотека стандартных подсистем release's own help of
        // `CommonForms/ФормаНастроекОтчета` holds `src="CommonPicture.<name>"`
        // verbatim for the one picture the library does not have, beside
        // `../../mdpicture/id<uuid>/…` for those it has.
        let uuid = match help_reference(source, value, "help picture")? {
            HelpReference::Resolved(uuid) => uuid,
            HelpReference::Absent => return Ok(None),
        };
        names.insert(uuid.clone(), value.to_string());
        return Ok(Some(format!(
            "../../mdpicture/id{uuid}/{PICTURE_VARIANT_ID}"
        )));
    }
    // A link to an HTML template names the template's own document
    // (`<Reference>/Template`), any other its help page.
    let (reference, fragment, document) = match value
        .split_once("/Help")
        .map(|split| (split, HELP_DOCUMENT_ID))
        .or_else(|| {
            value
                .split_once("/Template")
                .map(|split| (split, HTML_TEMPLATE_DOCUMENT_ID))
        }) {
        Some(((reference, ""), document)) => (reference, "", document),
        Some(((reference, fragment), document)) if fragment.starts_with('#') => {
            (reference, fragment, document)
        }
        _ => return Ok(None),
    };
    if !is_stored_link_anchor(text, value_start) || !is_help_link_reference(reference) {
        return Ok(None);
    }
    // A link to an object the configuration does not have is stored as the
    // readable name itself: all 89 ERP УХ helps that link one (`Subsystem.
    // ЦеныИСкидки/Help`, a form of a business process the tree lacks) hold it
    // verbatim, exactly like the `_/Help` that is no reference at all.
    match help_reference(source, reference, "help link")? {
        HelpReference::Resolved(uuid) => {
            names.insert(uuid.clone(), reference.to_string());
            Ok(Some(format!("../id{uuid}/{document}{fragment}")))
        }
        HelpReference::Absent => Ok(None),
    }
}

/// Whether the attribute value at `value_start` sits in a lowercase `<a …>`
/// start tag: the only place the platform stores a readable link as a link.
///
/// The exporter names a stored link on `<a>` and `<A>` alike and never on any
/// other tag (`help_link_marker_is_anchor`); anywhere else a readable spelling
/// is what the platform stored. The platform is stricter still about the case:
/// ERP УХ holds 10 565 links stored from `<a>` and not one from `<A>`, and the
/// four `<A href="Report.…/Help">` of three reports' help name reports the
/// tree has and are stored readable.
fn is_stored_link_anchor(text: &str, value_start: usize) -> bool {
    crate::mssql_dump::help_link_marker_is_anchor(text, value_start)
        && text[..value_start]
            .rfind('<')
            .is_some_and(|tag| text[tag + 1..].starts_with('a'))
}

fn help_reference(
    source: Option<&dyn MetadataSource>,
    reference: &str,
    what: &str,
) -> Result<HelpReference> {
    source
        .ok_or_else(|| anyhow!("{what} `{reference}` needs the source tree to resolve its uuid"))?
        .help_reference(reference)
        .with_context(|| format!("{what} `{reference}` does not resolve"))
}

/// Whether `reference` is spelled like a metadata reference the exporter
/// writes for a link: `<Class>.<Name>` pairs whose first class is a
/// configuration class. A value that is not -- `_/Help` is stored literally by
/// one ERP УХ form -- is left as it is.
fn is_help_link_reference(reference: &str) -> bool {
    let parts = reference.split('.').collect::<Vec<_>>();
    parts.len() >= 2
        && parts.len() % 2 == 0
        && parts.iter().all(|part| {
            !part.is_empty()
                && !part
                    .chars()
                    .any(|ch| ch.is_whitespace() || matches!(ch, '/' | '\\' | '"' | '#'))
        })
        && (parts[0] == "Configuration" || metadata_reference_source_folder(reference).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_source_roundtrip_allows_only_native_removal_of_the_last_lf() {
        // BER710 report help uses the default HTML 4.0 DOCTYPE, a UTF-8
        // BOM, a help stylesheet link, and one LF behind the final tag.
        let page = concat!(
            "\u{feff}<!DOCTYPE html PUBLIC \"-//W3C//DTD HTML 4.0 Transitional//EN\">",
            "<html><head><link rel=\"stylesheet\" type=\"text/css\" ",
            "href=\"v8help://service_book/service_style\"></link></head>",
            "<body>\n<p>Help text.</p>\n</body></html>",
        );
        let source = format!("{page}\n");
        assert!(help_html_source_input_equal(
            source.as_bytes(),
            page.as_bytes()
        ));
        assert!(!help_html_source_input_equal(source.as_bytes(), b"<html/>"));
        assert!(!help_html_source_input_equal(
            format!("{page}\n\n").as_bytes(),
            page.as_bytes(),
        ));
        assert!(!help_html_source_input_equal(
            b"<html><body>Unclosed fragment\n",
            b"<html><body>Unclosed fragment",
        ));
        assert!(!help_html_source_input_equal(
            source.as_bytes(),
            page.replace("Help text.", "Other text.").as_bytes(),
        ));
    }

    #[test]
    fn authored_help_reads_back_as_canonical_html() {
        let authored = concat!(
            "<!doctype html><HTML><BODY>",
            "<IMG src=\"_files/Pic1\"><IMG src=\"_files/Missing.png\">",
            "</BODY></HTML>"
        );
        let has_attachment = |name: &str| name == "Pic1";
        let stored = html_page_storage_bytes_with_attachments(
            authored.as_bytes(),
            HtmlPageOwner::Help,
            None,
            has_attachment,
        )
        .unwrap();
        let stored_text = String::from_utf8(stored.clone()).unwrap();
        assert!(
            stored_text.contains("src=\"038b5c85-fb1c-4082-9c4c-e69f8928bf3a_files/Pic1\""),
            "{stored_text}"
        );
        assert!(
            stored_text.contains("src=\"_files/Missing.png\""),
            "{stored_text}"
        );
        let read_back = crate::mssql_dump::rewrite_help_links_with_attachments(
            &stored,
            &BTreeMap::new(),
            has_attachment,
        );
        assert_eq!(
            crate::mssql_dump::normalize_help_html(read_back, has_attachment),
            b"\xef\xbb\xbf<!DOCTYPE html><html><body><img src=\"_files/Pic1\"></img><img src=\"_files/Missing.png\"></img></body></html>"
        );
    }

    #[test]
    fn stores_an_exported_page_the_way_the_platform_does() {
        let root = std::env::temp_dir().join(format!(
            "ibcmd-rs-help-pages-{}",
            Uuid::new_v4().hyphenated()
        ));
        let _scratch = crate::test_scratch::TestScratch::adopt(&root);
        fs::create_dir_all(root.join("Catalogs")).unwrap();
        fs::create_dir_all(root.join("CommonPictures")).unwrap();
        fs::write(
            root.join("Catalogs").join("Товары.xml"),
            "<MetaDataObject><Catalog uuid=\"aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa\"><Properties><Name>Товары</Name></Properties></Catalog></MetaDataObject>",
        )
        .unwrap();
        fs::write(
            root.join("CommonPictures").join("Знак.xml"),
            "<MetaDataObject><CommonPicture uuid=\"bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb\"><Properties><Name>Знак</Name></Properties></CommonPicture></MetaDataObject>",
        )
        .unwrap();
        let source = MetadataSourceContext::new(root.clone());

        // A link on `<a>` keeps its anchor; one on `<area>` or `<A>` and a
        // value that is no reference are what the platform stored; pictures,
        // the attachment folder and the line ends take the stored spelling.
        let page = "<p><a href=\"Catalog.Товары/Help#Цены\">x</a><area href=\"Catalog.Товары/Help\"><a href=\"_/Help\">y</a><A href=\"Catalog.Товары/Help\">z</A></p>\n<img src=\"CommonPicture.Знак\"><img src=\"StdPicture.MoveUp\"><img src=\"StdPicture.Change\"><img src=\"_files/a b.png\">";
        let stored = html_page_storage_bytes(page.as_bytes(), HtmlPageOwner::Help, Some(&source));
        assert_eq!(
            String::from_utf8(stored.unwrap()).unwrap(),
            "<p><a href=\"../idaaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa/038b5c85-fb1c-4082-9c4c-e69f8928bf3a#Цены\">x</a><area href=\"Catalog.Товары/Help\"><a href=\"_/Help\">y</a><A href=\"Catalog.Товары/Help\">z</A></p>\r\n<img src=\"../../mdpicture/idbbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb/00000000-0000-0000-0000-000000000000\"><img src=\"../../mdpicture/idn-3\"><img src=\"../../mdpicture/id97b2cc97-d5c6-45fb-9824-9d6d73db21fe/00000000-0000-0000-0000-000000000000\"><img src=\"038b5c85-fb1c-4082-9c4c-e69f8928bf3a_files/a b.png\">"
        );
        let template = html_page_storage_bytes(
            b"<img src=\"_files/a.png\">",
            HtmlPageOwner::Template,
            Some(&source),
        );
        assert_eq!(
            template.unwrap(),
            b"<img src=\"8eb4fad1-1fa6-403e-970f-2c12dbb43e23_files/a.png\">"
        );

        // An object the tree does not have is stored by its readable name;
        // without a tree to look in, or -- where the file system finds it
        // anyway -- spelled in another case than the tree's, it is refused.
        let absent = "<a href=\"Catalog.Нет/Help\">";
        assert_eq!(
            html_page_storage_bytes(absent.as_bytes(), HtmlPageOwner::Help, Some(&source)).unwrap(),
            absent.as_bytes()
        );
        assert!(html_page_storage_bytes(absent.as_bytes(), HtmlPageOwner::Help, None).is_err());
        if cfg!(windows) {
            let other_case = "<a href=\"Catalog.товары/Help\">".as_bytes();
            assert!(
                html_page_storage_bytes(other_case, HtmlPageOwner::Help, Some(&source)).is_err()
            );
        }
    }
}
