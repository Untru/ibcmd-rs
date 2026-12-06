//! The spreadsheet template writer: `Template.xml` in, the MOXCEL body the
//! platform stores out.
//!
//! The stored body is one positional record (the grammar below consumes all
//! 14 046 ERP УХ and 61 БСП spreadsheet rows field for field):
//!
//! ```text
//! {8,1,12, <language>, <default format>, <lines>, 0, <header/footer x6>,
//!  <template mode>, <step direction>,
//!  N, (row, format, n, (column, cell) x n) x N,
//!  <default column set>, <height>, M, <column set> x M, P, (row, set) x P,
//!  <last drawing id>, D, <drawing> x D,
//!  V, (<row group>, -1) x V, H, (<column group>, -1) x H, 0, 0,
//!  <merges>, <row merges>, <column merges>, <named items>, "",
//!  <print properties>, <print area>, <10 scalars>,
//!  F, <format> x F, <fonts>, <number formats>, <value types>,
//!  <control types>, <palette>, <pictures>, 0, 0, "", 0, <print record>,
//!  <palette overrides>, <masks>, 0, 0, 1, 0, 0, 0}
//! ```
//!
//! Every document-level table -- formats, fonts, lines, pictures, the colour
//! palette, number formats, masks, value and control types -- is numbered by
//! first use in the order the body itself is written: the leading default
//! format, the header/footer records, the rows with their cells and notes, the
//! column sets, the drawings, the group/header colour scalars and then the
//! format table itself. The exporter numbers the same objects by first use in
//! its own XML order, so a `Template.xml` it wrote is renumbered here and read
//! back to the same indexes.
//!
//! Whatever the source does not spell is refused rather than guessed.

use std::collections::HashMap;

use anyhow::{Context, Result, anyhow, bail, ensure};
use quick_xml::Reader;
use quick_xml::escape::{resolve_xml_entity, unescape};
use quick_xml::events::{BytesStart, Event};

use ibcmd_compiler_families::compiler::{
    bodies::mxl::{
        MOXCEL_HEADER, verify_compatible_mxl_plain_with_policy,
        verify_evidenced_mxl_plain_with_policy,
    },
    families::template_payload,
};
use ibcmd_core::{source_policy::SourceOperationPolicy, storage::StorageBuildError};
use ibcmd_metadata_blob::{MetadataSourceContext, SpreadsheetNumberFormatHint};
use ibcmd_metadata_source::MetadataSource;
use ibcmd_module_blob::{PackedRawDeflatedBlob, deflate_raw, hex_sha256};
use ibcmd_schema::spreadsheet_language::MoxelLanguageWriteProfile;

const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";
const CELL_LINE_KIND: &str = "f527dc88-1d39-40b3-bcbb-d98b690ead68";
const DRAWING_LINE_KIND: &str = "b7438842-27cc-42a3-846f-2250cd9c1bc3";
/// The value type a stored `<r>` reference carries; the XML publishes only the
/// index, and every stored reference of both corpora names this type.
const REFERENCE_VALUE_TYPE: &str = "3031edd8-c3df-47b2-98ca-47f628d4ec18";
const STRUCTURE_VALUE_TYPE: &str = "4238019d-7e49-4fc9-91db-b6b951d5cf8e";
const ARRAY_VALUE_TYPE: &str = "51e7a0d2-530b-11d4-b98a-008048da3034";
const PALETTE_COLORS_NS: &str = "http://v8.1c.ru/8.1/data/ui/colors/palette";
const WEB_COLORS_NS: &str = "http://v8.1c.ru/8.1/data/ui/colors/web";
const WINDOWS_COLORS_NS: &str = "http://v8.1c.ru/8.1/data/ui/colors/windows";
const CURRENT_CONFIG_NS: &str = "http://v8.1c.ru/8.1/data/enterprise/current-config";
const SYSTEM_FONTS_NS: &str = "http://v8.1c.ru/8.1/data/ui/fonts/system";

/// Historical stored-row compatibility representation, from `{8,` to the
/// closing brace, with the platform's line layout. This preserves the
/// separately observed nonzero-language-flag profile for raw body research;
/// the public XML-to-blob packer instead uses fresh configuration import.
#[doc(hidden)]
pub fn write_native_moxel_body(xml: &[u8], source: Option<&dyn MetadataSource>) -> Result<String> {
    write_native_moxel_body_with_language_profile(
        xml,
        source,
        MoxelLanguageWriteProfile::HistoricalStoredBody,
    )
}

fn write_native_moxel_body_with_language_profile(
    xml: &[u8],
    source: Option<&dyn MetadataSource>,
    language_profile: MoxelLanguageWriteProfile,
) -> Result<String> {
    // Element spans index the text behind the byte-order mark.
    let xml = xml.strip_prefix(b"\xef\xbb\xbf").unwrap_or(xml);
    let root = parse_dom(xml)?;
    if root.name != "document" {
        bail!(
            "SpreadsheetDocument XML root is <{}>, not <document>",
            root.name
        );
    }
    let source_text = std::str::from_utf8(xml).context("SpreadsheetDocument XML is not UTF-8")?;
    let document = Document::collect(&root, source_text)?;
    let mut writer = BodyWriter::new(&document, source, language_profile);
    let body = writer.write()?;
    Ok(layout(&body).replace('\n', "\r\n"))
}

pub fn pack_moxel_spreadsheet_blob_from_xml(xml: &[u8]) -> Result<PackedRawDeflatedBlob> {
    pack_moxel_spreadsheet_blob_from_xml_with_source_and_hint(xml, None, None)
}

pub fn pack_moxel_spreadsheet_blob_from_xml_with_source(
    xml: &[u8],
    source: Option<&MetadataSourceContext>,
) -> Result<PackedRawDeflatedBlob> {
    pack_moxel_spreadsheet_blob_from_xml_with_source_and_hint(xml, source, None)
}

/// The spreadsheet template body the platform stores for a `Template.xml`
/// (see `compiler::bodies::mxl_native`). The number-format hint is not needed:
/// the body's number-format table is read off the XML itself.
pub fn pack_moxel_spreadsheet_blob_from_xml_with_source_and_hint(
    xml: &[u8],
    source: Option<&MetadataSourceContext>,
    number_format_hint: Option<&SpreadsheetNumberFormatHint>,
) -> Result<PackedRawDeflatedBlob> {
    pack_moxel_spreadsheet_blob_for_configuration_xml_import(xml, source, number_format_hint)
}

/// Fresh configuration XML import, including CF bootstrap. Unlike the
/// historical stored-row writer, this route has its own native language
/// envelope evidence. Partial import can separately preserve an unchanged
/// existing language record after compilation.
pub(crate) fn pack_moxel_spreadsheet_blob_for_configuration_xml_import(
    xml: &[u8],
    source: Option<&MetadataSourceContext>,
    _number_format_hint: Option<&SpreadsheetNumberFormatHint>,
) -> Result<PackedRawDeflatedBlob> {
    let source = source.map(|source| source as &dyn MetadataSource);
    let body = write_native_moxel_body_with_language_profile(
        xml,
        source,
        MoxelLanguageWriteProfile::ConfigurationXmlImport,
    )?;
    let plain = format!("MOXCEL\0\u{8}\0\u{1}\0\u{c}\0\u{feff}{body}");
    let blob = deflate_raw(plain.as_bytes())?;
    let output_sha256 = hex_sha256(&blob);
    Ok(PackedRawDeflatedBlob {
        blob,
        plain_bytes: plain.len(),
        output_sha256,
    })
}

fn source_parts(
    parts: &[&[u8]],
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>> {
    check()?;
    let length = parts.iter().try_fold(0usize, |total, part| {
        total
            .checked_add(part.len())
            .ok_or(StorageBuildError::RetainedByteCountOverflow)
    })?;
    let mut result = Vec::new();
    result
        .try_reserve_exact(length)
        .map_err(|error| StorageBuildError::AllocationFailed {
            resource: "spreadsheet template bytes",
            reason: error.to_string(),
        })?;
    for part in parts {
        for chunk in part.chunks(8192) {
            check()?;
            result.extend_from_slice(chunk);
        }
    }
    check()?;
    Ok(result)
}

fn pack_source_plain(
    plain: &[u8],
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>> {
    let packed =
        ibcmd_module_blob::deflate_raw_checked(plain, &mut || check().map_err(anyhow::Error::new))?;
    template_payload::verify_exact_text_source(&packed, plain, check)?;
    Ok(packed)
}

/// Ordinary main-source staging uses the same spreadsheet writer and exact
/// grammar, but not the standalone DEFLATE expansion budget. Only the
/// explicit Source adapter selects this path.
pub fn compile_spreadsheet_template_with_policy(
    xml: &[u8],
    source: Option<&MetadataSourceContext>,
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>> {
    check()?;
    if policy == SourceOperationPolicy::Bounded {
        return Ok(super::template::compile_evidenced_template(
            super::template::TemplateKind::SpreadsheetDocument,
            super::template::TemplateSource::Spreadsheet {
                xml,
                source,
                number_format_hint: None,
            },
        )?);
    }
    let body = write_native_moxel_body_with_language_profile(
        xml,
        source.map(|source| source as &dyn MetadataSource),
        MoxelLanguageWriteProfile::ConfigurationXmlImport,
    )?;
    check()?;
    let plain = source_parts(&[MOXCEL_HEADER, b"\xef\xbb\xbf", body.as_bytes()], check)?;
    verify_evidenced_mxl_plain_with_policy(&plain, policy)?;
    check()?;
    pack_source_plain(&plain, check)
}

/// A target-aware template patch must validate the complete compressed row,
/// including an unchanged companion, before retaining any of its bytes.
#[doc(hidden)]
pub fn inflate_template_patch(blob: &[u8]) -> Result<Vec<u8>> {
    const LIMIT: usize = 8 * 1024 * 1024;
    ensure!(blob.len() <= LIMIT, "template compressed row exceeds 8 MiB");
    let mut decoder = flate2::Decompress::new(false);
    let mut plain = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let before_in = decoder.total_in();
        let before_out = decoder.total_out();
        let capacity = chunk.len().min(LIMIT + 1 - plain.len());
        let status = decoder.decompress(
            &blob[before_in as usize..],
            &mut chunk[..capacity],
            flate2::FlushDecompress::None,
        )?;
        let produced = (decoder.total_out() - before_out) as usize;
        plain.extend_from_slice(&chunk[..produced]);
        ensure!(plain.len() <= LIMIT, "template decoded row exceeds 8 MiB");
        if status == flate2::Status::StreamEnd {
            ensure!(
                decoder.total_in() == blob.len() as u64,
                "template trailing compressed bytes"
            );
            return Ok(plain);
        }
        ensure!(
            decoder.total_in() != before_in || produced != 0,
            "template incomplete DEFLATE stream"
        );
    }
}

#[doc(hidden)]
pub fn inflate_template_patch_with_policy(
    blob: &[u8],
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>> {
    check()?;
    if policy == SourceOperationPolicy::Bounded {
        inflate_template_patch(blob)
    } else {
        Ok(template_payload::decode_text_source(blob, check)?)
    }
}

#[doc(hidden)]
pub fn preserve_identical_template_blob(base: &[u8], compiled: &[u8]) -> Result<Vec<u8>> {
    preserve_identical_template_blob_with_policy(
        base,
        compiled,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

#[doc(hidden)]
pub fn preserve_identical_template_blob_with_policy(
    base: &[u8],
    compiled: &[u8],
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>> {
    let base_plain = inflate_template_patch_with_policy(base, policy, check)?;
    let compiled_plain = inflate_template_patch_with_policy(compiled, policy, check)?;
    let selected = if base_plain == compiled_plain {
        base
    } else {
        compiled
    };
    if policy == SourceOperationPolicy::Source {
        source_parts(&[selected], check)
    } else {
        Ok(selected.to_vec())
    }
}

/// Native partial spreadsheet imports retain the stored language flags, which
/// the XML does not publish. A base-free XML import still uses the writer's
/// evidenced defaults. Only an exactly equal decoded language setting can
/// inherit the old record; an intentional language edit keeps the new record.
#[doc(hidden)]
pub fn preserve_spreadsheet_language(base: &[u8], compiled: &[u8]) -> Result<Vec<u8>> {
    preserve_spreadsheet_language_with_policy(
        base,
        compiled,
        SourceOperationPolicy::Bounded,
        &mut || Ok(()),
    )
}

#[doc(hidden)]
pub fn preserve_spreadsheet_language_with_policy(
    base: &[u8],
    compiled: &[u8],
    policy: SourceOperationPolicy,
    check: &mut dyn FnMut() -> Result<(), StorageBuildError>,
) -> Result<Vec<u8>> {
    use crate::compiler::families::native::{outline_with_policy, required_list, required_token};
    use ibcmd_form_body::record_text::scan_braced_fields;
    const HEADER: &[u8] = b"MOXCEL\0\x08\0\x01\0\x0c\0";
    const BOM: &[u8] = b"\xef\xbb\xbf";
    fn language(
        plain: &[u8],
        policy: SourceOperationPolicy,
    ) -> Result<(
        &str,
        std::ops::Range<usize>,
        Vec<crate::compiler::families::native::NativeValue>,
    )> {
        verify_compatible_mxl_plain_with_policy(plain, policy)?;
        ensure!(
            plain.starts_with(HEADER),
            "template language patch requires the native MOXCEL header"
        );
        let body = &plain[HEADER.len()..];
        ensure!(
            body.starts_with(BOM),
            "template language patch requires UTF-8 BOM"
        );
        let parsed = outline_with_policy(body, 4, 0, policy)?;
        ensure!(
            parsed.head[0].as_token() == Some("8")
                && parsed.head[1].as_token() == Some("1")
                && parsed.head[2].as_token() == Some("12"),
            "unmeasured template language root revision"
        );
        let values = required_list(&parsed.head[3], "template language")?;
        let count = required_token(&values[3], "template language count")?.parse::<usize>()?;
        ensure!(
            count <= 64 && values.len() == count * 3 + 5,
            "unmeasured template language shape"
        );
        ensure!(
            matches!(values[2].as_token(), Some("0" | "1"))
                && matches!(values.last().and_then(|v| v.as_token()), Some("0" | "1")),
            "unmeasured template language flags"
        );
        ensure!(
            values[0].as_text().is_some()
                && values[1].as_text().is_some()
                && values[4..values.len() - 1]
                    .iter()
                    .all(|v| v.as_text().is_some()),
            "unmeasured template language settings"
        );
        let settings = values
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 2 && *i != values.len() - 1)
            .map(|(_, v)| v.clone())
            .collect();
        let text = std::str::from_utf8(&body[BOM.len()..])?;
        let spans = scan_braced_fields(text, 0)?;
        Ok((text, spans[3].clone(), settings))
    }
    let base_plain = inflate_template_patch_with_policy(base, policy, check)?;
    let compiled_plain = inflate_template_patch_with_policy(compiled, policy, check)?;
    let (base_text, base_range, base_settings) = language(&base_plain, policy)?;
    check()?;
    let (compiled_text, compiled_range, compiled_settings) = language(&compiled_plain, policy)?;
    check()?;
    if base_settings != compiled_settings
        || base_text[base_range.clone()] == compiled_text[compiled_range.clone()]
    {
        return if policy == SourceOperationPolicy::Source {
            source_parts(&[compiled], check)
        } else {
            Ok(compiled.to_vec())
        };
    }
    if policy == SourceOperationPolicy::Source {
        let patched = source_parts(
            &[
                &compiled_plain[..HEADER.len() + BOM.len()],
                &compiled_text.as_bytes()[..compiled_range.start],
                &base_text.as_bytes()[base_range],
                &compiled_text.as_bytes()[compiled_range.end..],
            ],
            check,
        )?;
        verify_compatible_mxl_plain_with_policy(&patched, policy)?;
        check()?;
        return pack_source_plain(&patched, check);
    }
    let mut text = compiled_text.to_owned();
    text.replace_range(compiled_range, &base_text[base_range]);
    let mut patched = compiled_plain[..HEADER.len() + BOM.len()].to_vec();
    patched.extend_from_slice(text.as_bytes());
    ensure!(
        patched.len() <= 8 * 1024 * 1024,
        "template patched row exceeds 8 MiB"
    );
    ibcmd_module_blob::deflate_raw(&patched)
}

// ---------------------------------------------------------------------------
// XML tree
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Node {
    /// Local name.
    name: String,
    namespace: Option<String>,
    type_namespace: Option<String>,
    type_attribute_namespace: Option<String>,
    /// Qualified attribute names as written, with unescaped values.
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
    /// In-scope namespace of a QName in the element text.
    text_namespace: Option<String>,
    /// The element's byte span in the source, start tag to end tag.
    span: (usize, usize),
}

impl Node {
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |child| child.name == name)
    }

    fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// An attribute by local name, whatever prefix it is written with, xmlns
    /// declarations aside.
    fn attribute_local(&self, local: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| {
                !key.starts_with("xmlns")
                    && key.rsplit_once(':').map_or(key.as_str(), |(_, name)| name) == local
            })
            .map(|(_, value)| value.as_str())
    }

    fn xsi_type(&self) -> Option<&str> {
        self.attribute_local("type")
    }

    fn is_nil(&self) -> bool {
        self.attribute_local("nil") == Some("true")
    }

    /// The namespace an `xmlns:<prefix>` declared on this very element binds.
    fn own_namespace(&self, prefix: &str) -> Option<&str> {
        self.attribute(&format!("xmlns:{prefix}"))
    }

    fn text_of(&self, name: &str) -> Option<&str> {
        self.child(name).map(|child| child.text.as_str())
    }

    fn only_children(&self, allowed: &[&str], owner: &str) -> Result<()> {
        for child in &self.children {
            if !allowed.contains(&child.name.as_str()) {
                bail!("<{}> inside <{owner}> has no writer", child.name);
            }
        }
        Ok(())
    }

    fn only_attributes(&self, allowed: &[&str], owner: &str) -> Result<()> {
        for (key, _) in &self.attributes {
            if key.starts_with("xmlns") {
                continue;
            }
            let local = key.rsplit_once(':').map_or(key.as_str(), |(_, name)| name);
            if !allowed.contains(&local) {
                bail!("attribute {key} of <{owner}> has no writer");
            }
        }
        Ok(())
    }

    fn value_list_attribute_count(&self) -> usize {
        self.attributes
            .iter()
            .filter(|(key, _)| !ibcmd_schema::spreadsheet_value_list::is_namespace_declaration(key))
            .count()
    }
}

fn parse_dom(xml: &[u8]) -> Result<Node> {
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().trim_text(false);
    let mut buffer = Vec::new();
    let mut stack: Vec<Node> = Vec::new();
    let mut root = None;
    loop {
        // Text is an event of its own (nothing is trimmed), so the position
        // in front of a tag event is that tag's `<`.
        let before = reader.buffer_position() as usize;
        match reader
            .read_event_into(&mut buffer)
            .context("SpreadsheetDocument XML is not well-formed")?
        {
            Event::Start(start) => {
                let mut node = start_node(&start, &stack)?;
                node.span.0 = before;
                stack.push(node);
            }
            Event::Empty(start) => {
                let mut node = start_node(&start, &stack)?;
                node.span = (before, reader.buffer_position() as usize);
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root = Some(node),
                }
            }
            Event::End(_) => {
                let mut node = stack
                    .pop()
                    .ok_or_else(|| anyhow!("SpreadsheetDocument XML closes an unopened element"))?;
                if let Some((prefix, _)) = node.text.trim().split_once(':') {
                    node.text_namespace = node
                        .own_namespace(prefix)
                        .or_else(|| {
                            stack
                                .iter()
                                .rev()
                                .find_map(|parent| parent.own_namespace(prefix))
                        })
                        .map(str::to_owned);
                }
                node.span.1 = reader.buffer_position() as usize;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root = Some(node),
                }
            }
            Event::Text(text) => {
                if let Some(node) = stack.last_mut() {
                    let decoded = text.decode()?;
                    node.text.push_str(&unescape(&decoded)?);
                }
            }
            Event::CData(text) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&text.decode()?);
                }
            }
            Event::GeneralRef(reference) => {
                if let Some(node) = stack.last_mut() {
                    if let Some(ch) = reference.resolve_char_ref()? {
                        node.text.push(ch);
                    } else {
                        let entity = reference.decode()?;
                        let value = resolve_xml_entity(&entity)
                            .ok_or_else(|| anyhow!("unrecognized XML entity: {entity}"))?;
                        node.text.push_str(value);
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    root.ok_or_else(|| anyhow!("SpreadsheetDocument XML has no root element"))
}

fn start_node(start: &BytesStart<'_>, ancestors: &[Node]) -> Result<Node> {
    let qualified = String::from_utf8_lossy(start.name().as_ref()).into_owned();
    let name = qualified
        .rsplit_once(':')
        .map_or(qualified.as_str(), |(_, local)| local)
        .to_string();
    let mut attributes = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute?;
        let key = String::from_utf8_lossy(attribute.key.as_ref()).into_owned();
        let value = attribute.unescape_value()?.into_owned();
        attributes.push((key, value));
    }
    let resolve = |qualified: &str| {
        let declaration = qualified.split_once(':').map_or_else(
            || "xmlns".to_owned(),
            |(prefix, _)| format!("xmlns:{prefix}"),
        );
        attributes
            .iter()
            .find(|(key, _)| key == &declaration)
            .map(|(_, uri)| uri.clone())
            .or_else(|| {
                ancestors.iter().rev().find_map(|node| {
                    node.attributes
                        .iter()
                        .find(|(key, _)| key == &declaration)
                        .map(|(_, uri)| uri.clone())
                })
            })
    };
    let namespace = resolve(&qualified);
    let type_attribute = attributes
        .iter()
        .find(|(key, _)| key.rsplit(':').next() == Some("type"));
    let type_namespace = type_attribute.and_then(|(_, value)| resolve(value));
    // A default XML namespace applies to elements, never to attributes.
    let type_attribute_namespace =
        type_attribute.and_then(|(key, _)| key.split_once(':').and_then(|_| resolve(key)));
    Ok(Node {
        name,
        namespace,
        type_namespace,
        type_attribute_namespace,
        attributes,
        children: Vec::new(),
        text: String::new(),
        text_namespace: None,
        span: (0, 0),
    })
}

// ---------------------------------------------------------------------------
// Scalar helpers
// ---------------------------------------------------------------------------

fn parse_i64(text: &str, what: &str) -> Result<i64> {
    text.trim()
        .parse::<i64>()
        .map_err(|_| anyhow!("{what} `{text}` is not an integer"))
}

fn parse_usize(text: &str, what: &str) -> Result<usize> {
    text.trim()
        .parse::<usize>()
        .map_err(|_| anyhow!("{what} `{text}` is not a non-negative integer"))
}

fn parse_bool(text: &str, what: &str) -> Result<bool> {
    match text.trim() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => bail!("{what} `{other}` is not a boolean"),
    }
}

fn required_text<'a>(node: &'a Node, name: &str, owner: &str) -> Result<&'a str> {
    node.text_of(name)
        .ok_or_else(|| anyhow!("<{owner}> has no <{name}>"))
}

fn required_i64(node: &Node, name: &str, owner: &str) -> Result<i64> {
    parse_i64(
        required_text(node, name, owner)?,
        &format!("<{owner}><{name}>"),
    )
}

fn required_usize(node: &Node, name: &str, owner: &str) -> Result<usize> {
    parse_usize(
        required_text(node, name, owner)?,
        &format!("<{owner}><{name}>"),
    )
}

fn optional_usize(node: &Node, name: &str, owner: &str) -> Result<Option<usize>> {
    node.text_of(name)
        .map(|text| parse_usize(text, &format!("<{owner}><{name}>")))
        .transpose()
}

/// A 1C string literal.
fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        if ch == '"' {
            out.push('"');
        }
        out.push(ch);
    }
    out.push('"');
    out
}

fn is_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

fn uuid_text(text: &str, what: &str) -> Result<String> {
    let trimmed = text.trim();
    if !is_uuid(trimmed) {
        bail!("{what} `{text}` is not a uuid");
    }
    Ok(trimmed.to_ascii_lowercase())
}

// ---------------------------------------------------------------------------
// Brace writer
// ---------------------------------------------------------------------------

/// Accumulates compact brace text; [`layout`] gives it the platform's line
/// breaks once the whole body is written.
#[derive(Default)]
struct Out {
    text: String,
}

impl Out {
    fn open(&mut self) {
        self.text.push('{');
    }

    fn close(&mut self) {
        self.text.push('}');
    }

    fn comma(&mut self) {
        self.text.push(',');
    }

    fn raw(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn record(&mut self, record: &str) {
        self.text.push_str(record);
    }
}

/// The platform's layout of brace text: a line break before every `{` but the
/// very first, and before a `}` that closes right behind another `}`; string
/// contents are copied as they are. Line breaks are `\n` here and become CRLF
/// afterwards, together with every `\n` inside a string -- which is how the
/// platform stores a text's own line breaks.
fn layout(compact: &str) -> String {
    let mut text = String::with_capacity(compact.len() + compact.len() / 8);
    let mut in_string = false;
    for ch in compact.chars() {
        if in_string {
            text.push(ch);
            if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                text.push(ch);
            }
            '{' => {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push('{');
            }
            '}' => {
                if text.ends_with('}') {
                    text.push('\n');
                }
                text.push('}');
            }
            _ => text.push(ch),
        }
    }
    text
}

// ---------------------------------------------------------------------------
// Document collection
// ---------------------------------------------------------------------------

/// Header/footer elements in the order the body stores their records.
const HEADER_FOOTER_BLOCK: [&str; 6] = [
    "leftHeader",
    "leftFooter",
    "centerHeader",
    "centerFooter",
    "rightHeader",
    "rightFooter",
];

#[derive(Default)]
struct Document<'a> {
    /// The source, which a chart drawing is handed to the chart codec from.
    source_text: &'a str,
    language: Option<&'a Node>,
    column_sets: Vec<&'a Node>,
    rows: Vec<&'a Node>,
    template_mode: bool,
    step_direction: Option<&'a str>,
    default_format_index: Option<usize>,
    height: Option<usize>,
    vg_rows: Option<usize>,
    vg_levels: Option<usize>,
    row_groups: Vec<&'a Node>,
    column_groups: Vec<&'a Node>,
    merges: Vec<&'a Node>,
    vertical_page_breaks: Vec<i64>,
    vertical_unmerges: Vec<&'a Node>,
    horizontal_unmerges: Vec<&'a Node>,
    named_items: Vec<&'a Node>,
    print_settings: Option<&'a Node>,
    print_area: Option<&'a Node>,
    repeat_rows: Option<&'a Node>,
    group_colors: [Option<&'a Node>; 4],
    lines: Vec<&'a Node>,
    fonts: Vec<&'a Node>,
    formats: Vec<&'a Node>,
    pictures: Vec<&'a Node>,
    drawings: Vec<&'a Node>,
    headers_footers: [Option<&'a Node>; 6],
}

impl<'a> Document<'a> {
    fn collect(root: &'a Node, source_text: &'a str) -> Result<Self> {
        let mut document = Document {
            source_text,
            ..Document::default()
        };
        for child in &root.children {
            match child.name.as_str() {
                "languageSettings" => {
                    if document.language.replace(child).is_some() {
                        bail!("the document spells <languageSettings> twice");
                    }
                }
                "columns" => document.column_sets.push(child),
                "rowsItem" => document.rows.push(child),
                "templateMode" => {
                    document.template_mode = parse_bool(&child.text, "<templateMode>")?
                }
                "stepDirection" => document.step_direction = Some(child.text.as_str()),
                "defaultFormatIndex" => {
                    document.default_format_index =
                        Some(parse_usize(&child.text, "<defaultFormatIndex>")?)
                }
                "height" => document.height = Some(parse_usize(&child.text, "<height>")?),
                "vgRows" => document.vg_rows = Some(parse_usize(&child.text, "<vgRows>")?),
                "vgLevels" => document.vg_levels = Some(parse_usize(&child.text, "<vgLevels>")?),
                "vg" => document.row_groups.push(child),
                "hg" => document.column_groups.push(child),
                "verticalPageBreak" => {
                    child.only_children(&["position"], "verticalPageBreak")?;
                    document.vertical_page_breaks.push(required_i64(
                        child,
                        "position",
                        "verticalPageBreak",
                    )?);
                }
                "merge" => document.merges.push(child),
                "verticalUnmerge" => document.vertical_unmerges.push(child),
                "horizontalUnmerge" => document.horizontal_unmerges.push(child),
                "namedItem" => document.named_items.push(child),
                "printSettings" => document.print_settings = Some(child),
                "printArea" => document.print_area = Some(child),
                "repeatRows" => document.repeat_rows = Some(child),
                "groupsBackColor" => document.group_colors[0] = Some(child),
                "groupsColor" => document.group_colors[1] = Some(child),
                "headersBackColor" => document.group_colors[2] = Some(child),
                "headersColor" => document.group_colors[3] = Some(child),
                "line" => document.lines.push(child),
                "font" => document.fonts.push(child),
                "format" => document.formats.push(child),
                "picture" => document.pictures.push(child),
                "drawing" => document.drawings.push(child),
                other => {
                    if let Some(slot) = HEADER_FOOTER_BLOCK.iter().position(|tag| *tag == other) {
                        document.headers_footers[slot] = Some(child);
                    } else {
                        bail!("<{other}> of a SpreadsheetDocument has no writer");
                    }
                }
            }
        }
        Ok(document)
    }
}

// ---------------------------------------------------------------------------
// Pools
// ---------------------------------------------------------------------------

/// Objects the XML numbers by position, renumbered by first use.
#[derive(Default)]
struct IdentityPool {
    /// XML key -> stored position (0-based).
    positions: HashMap<usize, usize>,
    /// Stored order, as XML keys.
    order: Vec<usize>,
}

impl IdentityPool {
    fn intern(&mut self, key: usize) -> usize {
        if let Some(position) = self.positions.get(&key) {
            return *position;
        }
        let position = self.order.len();
        self.positions.insert(key, position);
        self.order.push(key);
        position
    }
}

/// Values the body keeps once each, numbered by first use.
#[derive(Default)]
struct ContentPool {
    positions: HashMap<String, usize>,
    entries: Vec<String>,
}

impl ContentPool {
    fn intern(&mut self, entry: String) -> usize {
        if let Some(position) = self.positions.get(&entry) {
            return *position;
        }
        let position = self.entries.len();
        self.positions.insert(entry.clone(), position);
        self.entries.push(entry);
        position
    }
}

// ---------------------------------------------------------------------------
// Body writer
// ---------------------------------------------------------------------------

struct BodyWriter<'a, 'd> {
    document: &'a Document<'d>,
    source: Option<&'a dyn MetadataSource>,
    language_profile: MoxelLanguageWriteProfile,
    formats: IdentityPool,
    fonts: IdentityPool,
    lines: IdentityPool,
    pictures: IdentityPool,
    palette: ContentPool,
    overrides: Vec<(usize, String)>,
    number_formats: ContentPool,
    masks: ContentPool,
    value_types: ContentPool,
    control_types: ContentPool,
    /// Formats a drawing or a note names, which spend border members on
    /// drawing members.
    drawing_formats: std::collections::HashSet<usize>,
}

impl<'a, 'd> BodyWriter<'a, 'd> {
    fn new(
        document: &'a Document<'d>,
        source: Option<&'a dyn MetadataSource>,
        language_profile: MoxelLanguageWriteProfile,
    ) -> Self {
        Self {
            document,
            source,
            language_profile,
            formats: IdentityPool::default(),
            fonts: IdentityPool::default(),
            lines: IdentityPool::default(),
            pictures: IdentityPool::default(),
            palette: ContentPool::default(),
            overrides: Vec::new(),
            number_formats: ContentPool::default(),
            masks: ContentPool::default(),
            value_types: ContentPool::default(),
            control_types: ContentPool::default(),
            drawing_formats: std::collections::HashSet::new(),
        }
    }

    /// The stored reference of an XML format index: 0 for none, else the
    /// 1-based position in the stored table.
    fn format_ref(&mut self, xml_index: usize, owner: &str) -> Result<usize> {
        if xml_index == 0 {
            return Ok(0);
        }
        if xml_index > self.document.formats.len() {
            bail!(
                "{owner} names format {xml_index}, and the document spells {}",
                self.document.formats.len()
            );
        }
        Ok(self.formats.intern(xml_index) + 1)
    }

    fn write(&mut self) -> Result<String> {
        let document = self.document;
        self.mark_drawing_formats()?;

        // The leading default format is written first and claims its colours,
        // fonts and lines before anything else.
        let default_format = match document.default_format_index {
            Some(index) if index > 0 => {
                let node = *document.formats.get(index - 1).ok_or_else(|| {
                    anyhow!(
                        "<defaultFormatIndex> {index} names no format of {}",
                        document.formats.len()
                    )
                })?;
                // The exporter renumbers a line table that is not in the order
                // its published formats cite it, and it renumbers every format
                // but the leading default one. A default format that cites a
                // line therefore keeps the table in that very order -- the XML's
                // own, which is first-citation order -- so nothing is
                // renumbered. The platform's rows split both ways here (four
                // ERP УХ rows first-use, two last-use, of seventeen).
                let cites_line = node.children.iter().any(|member| {
                    matches!(
                        member.name.as_str(),
                        "border"
                            | "leftBorder"
                            | "topBorder"
                            | "rightBorder"
                            | "bottomBorder"
                            | "drawingBorder"
                    )
                });
                if cites_line {
                    for line in 0..document.lines.len() {
                        self.lines.intern(line);
                    }
                }
                self.format_record(node, false)?
            }
            _ => "{0}".to_string(),
        };

        let header_footers = self.header_footer_records()?;
        let rows = self.rows()?;
        let column_sets = self.column_sets()?;
        let drawings = self.drawings()?;
        let groups = self.groups()?;
        let merges = self.merges()?;
        let named_items = self.named_items()?;
        let print_properties = self.print_properties()?;
        let print_area = self.print_area()?;
        let scalars = self.scalars()?;
        let format_table = self.format_table()?;
        let fonts = self.font_table()?;
        let pictures = self.picture_table()?;
        let lines = self.line_table()?;

        let mut out = Out::default();
        out.open();
        out.raw("8,1,12,");
        self.language(&mut out)?;
        out.comma();
        out.record(&default_format);
        out.comma();
        out.record(&lines);
        out.raw(",0");
        for record in &header_footers {
            out.comma();
            out.record(record);
        }
        out.comma();
        out.raw(if document.template_mode { "1" } else { "0" });
        out.comma();
        out.raw(match document.step_direction {
            None => "2",
            Some("WithoutMove") => "3",
            Some(other) => bail!("<stepDirection> {other} has no stored code"),
        });
        out.comma();
        out.raw(&rows.count.to_string());
        out.text.push_str(&rows.text);
        out.comma();
        out.text.push_str(&column_sets);
        out.comma();
        out.text.push_str(&drawings);
        out.comma();
        out.text.push_str(&groups);
        out.comma();
        out.text.push_str(&merges);
        out.comma();
        out.text.push_str(&named_items);
        out.raw(",\"\",");
        out.text.push_str(&print_properties);
        out.comma();
        out.text.push_str(&print_area);
        out.comma();
        out.raw(&scalars);
        out.comma();
        out.text.push_str(&format_table);
        out.comma();
        out.text.push_str(&fonts);
        out.comma();
        self.content_table(&mut out, ContentTable::NumberFormats);
        out.comma();
        self.content_table(&mut out, ContentTable::ValueTypes);
        out.comma();
        self.content_table(&mut out, ContentTable::ControlTypes);
        out.comma();
        self.palette_table(&mut out);
        out.comma();
        out.text.push_str(&pictures);
        out.raw(",0,0,\"\",0,");
        out.record("{3,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,\"\",0,0,0,0,0,0,0}");
        out.comma();
        self.override_table(&mut out);
        out.comma();
        self.content_table(&mut out, ContentTable::Masks);
        out.raw(",0,0,1,0,0,0");
        out.close();
        Ok(out.text)
    }

    /// Formats a drawing or a note names spend members 1, 3 and 4 on drawing
    /// members; a format a cell, row or column also names keeps them.
    fn mark_drawing_formats(&mut self) -> Result<()> {
        let document = self.document;
        let mut drawing = std::collections::HashSet::new();
        for node in &document.drawings {
            drawing.insert(required_usize(node, "formatIndex", "drawing")?);
        }
        let mut cell = std::collections::HashSet::new();
        for item in &document.rows {
            let Some(row) = item.child("row") else {
                continue;
            };
            if let Some(index) = optional_usize(row, "formatIndex", "row")? {
                cell.insert(index);
            }
            for outer in row.children_named("c") {
                let Some(inner) = outer.child("c") else {
                    continue;
                };
                if let Some(index) = optional_usize(inner, "f", "c")? {
                    cell.insert(index);
                }
                if let Some(note) = inner.child("note") {
                    let index = required_usize(note, "formatIndex", "note")?;
                    drawing.insert(index);
                }
            }
        }
        for set in &document.column_sets {
            if let Some(index) = optional_usize(set, "formatIndex", "columns")? {
                cell.insert(index);
            }
            for item in set.children_named("columnsItem") {
                if let Some(column) = item.child("column")
                    && let Some(index) = optional_usize(column, "formatIndex", "column")?
                {
                    cell.insert(index);
                }
            }
        }
        for node in document.headers_footers.iter().flatten() {
            if let Some(index) = optional_usize(node, "f", &node.name)? {
                cell.insert(index);
            }
        }
        self.drawing_formats = drawing.difference(&cell).copied().collect();
        Ok(())
    }

    // -- language ----------------------------------------------------------

    fn language(&self, out: &mut Out) -> Result<()> {
        let Some(settings) = self.document.language else {
            let flags = self.language_profile.flags(1);
            out.record(&format!(
                "{{\"#\",\"\",{},1,\"#\",\"Язык по умолчанию\",\"Язык по умолчанию\",{}}}",
                flags.leading, flags.trailing,
            ));
            return Ok(());
        };
        settings.only_children(
            &["currentLanguage", "defaultLanguage", "languageInfo"],
            "languageSettings",
        )?;
        let current = settings.text_of("currentLanguage").unwrap_or_default();
        let default = settings.text_of("defaultLanguage").unwrap_or_default();
        let infos = settings.children_named("languageInfo").collect::<Vec<_>>();
        let flags = self.language_profile.flags(infos.len());
        let mut record = format!(
            "{{{},{},{},{}",
            quote(current),
            quote(default),
            flags.leading,
            infos.len()
        );
        for info in &infos {
            info.only_children(&["id", "code", "description"], "languageInfo")?;
            record.push_str(&format!(
                ",{},{},{}",
                quote(info.text_of("id").unwrap_or_default()),
                quote(info.text_of("code").unwrap_or_default()),
                quote(info.text_of("description").unwrap_or_default())
            ));
        }
        record.push_str(&format!(",{}}}", flags.trailing));
        out.record(&record);
        Ok(())
    }

    // -- header / footer ---------------------------------------------------

    fn header_footer_records(&mut self) -> Result<Vec<String>> {
        let mut records = Vec::with_capacity(6);
        for (node, tag) in self
            .document
            .headers_footers
            .into_iter()
            .zip(HEADER_FOOTER_BLOCK)
        {
            let Some(node) = node else {
                records.push("{0,0}".to_string());
                continue;
            };
            node.only_children(&["f", "tl", "tfl"], tag)?;
            let format = optional_usize(node, "f", tag)?.unwrap_or(0);
            let format = self.format_ref(format, tag)?;
            let record = match (node.child("tl"), node.child("tfl")) {
                // `{0,0}` is the absent record, which publishes nothing.
                (None, None) if format == 0 => {
                    bail!("<{tag}> names neither a format nor a text")
                }
                (None, None) => format!("{{0,{format}}}"),
                (Some(text), None) => {
                    format!("{{16,{format},{},0}}", localized_items(text, tag)?)
                }
                (None, Some(text)) => {
                    let items = localized_items(text, tag)?;
                    let plain = localized_items_stripped(text, tag)?;
                    format!("{{16,{format},{plain},1,{{1,{items},1}}}}")
                }
                (Some(_), Some(_)) => bail!("<{tag}> spells both <tl> and <tfl>"),
            };
            records.push(record);
        }
        Ok(records)
    }

    // -- rows --------------------------------------------------------------

    fn rows(&mut self) -> Result<RowsOut> {
        let document = self.document;
        let mut text = String::new();
        let mut count = 0usize;
        let mut last_index: Option<usize> = None;
        for item in &document.rows {
            item.only_children(&["index", "indexTo", "row"], "rowsItem")?;
            let index = required_usize(item, "index", "rowsItem")?;
            let index_to = optional_usize(item, "indexTo", "rowsItem")?.unwrap_or(index);
            if index_to < index || last_index.is_some_and(|last| index <= last) {
                bail!("<rowsItem> {index}..{index_to} is out of order");
            }
            last_index = Some(index_to);
            let row = item
                .child("row")
                .ok_or_else(|| anyhow!("<rowsItem> {index} has no <row>"))?;
            row.only_children(&["columnsID", "formatIndex", "empty", "c"], "row")?;
            let empty = match row.text_of("empty") {
                Some(text) => parse_bool(text, "<row><empty>")?,
                None => false,
            };
            let cells = row.children_named("c").collect::<Vec<_>>();
            if empty != cells.is_empty() {
                bail!("<rowsItem> {index} spells <empty> against its cells");
            }
            let xml_format = optional_usize(row, "formatIndex", "row")?.unwrap_or(0);
            for row_index in index..=index_to {
                let format = self.format_ref(xml_format, "a <row>")?;
                let mut out = Out {
                    text: std::mem::take(&mut text),
                };
                out.raw(&format!(",{row_index},{format},{}", cells.len()));
                let mut column = 0usize;
                for outer in &cells {
                    outer.only_children(&["i", "c"], "c")?;
                    if let Some(explicit) = optional_usize(outer, "i", "c")? {
                        column = explicit;
                    }
                    let inner = outer
                        .child("c")
                        .ok_or_else(|| anyhow!("a <c> of row {row_index} has no inner <c>"))?;
                    out.raw(&format!(",{column},"));
                    self.cell(&mut out, inner)?;
                    column += 1;
                }
                text = out.text;
                count += 1;
            }
        }
        Ok(RowsOut { count, text })
    }

    fn cell(&mut self, out: &mut Out, cell: &Node) -> Result<()> {
        cell.only_children(
            &[
                "f",
                "tl",
                "tfl",
                "parameter",
                "v",
                "r",
                "d",
                "detailParameter",
                "pictureParameter",
                "note",
                "control",
            ],
            "c",
        )?;
        let xml_format = optional_usize(cell, "f", "c")?.unwrap_or(0);
        let format = self.format_ref(xml_format, "a cell")?;
        let mut mask = 0u32;
        let mut members = String::new();

        let control = cell.child("control");
        let value = cell.child("v");
        let reference = cell.child("r");
        let detail = cell.child("d");
        let detail_parameter = cell.child("detailParameter");
        let picture_parameter = cell.child("pictureParameter");
        let text = cell.child("tl");
        let formatted = cell.child("tfl");
        let parameter = cell.child("parameter");
        let note = cell.child("note");

        if let Some(control) = control {
            if control.xsi_type() != Some("xs:base64Binary") {
                bail!("a cell <control> is not xs:base64Binary");
            }
            mask |= 1;
            members.push_str(&format!(",1,{{#base64:{}}}", base64_payload(&control.text)));
        }
        if let Some(value) = value {
            mask |= 1 << 1;
            members.push(',');
            members.push_str(&typed_value(value)?);
        }
        // `<r>` is what a stored reference publishes as, from either value
        // member; all 28 of ERP УХ are the detail value's.
        let detail_record = match (detail, reference) {
            (Some(detail), None) => Some(typed_value(detail)?),
            (None, Some(reference)) => Some(format!(
                "{{\"#\",{REFERENCE_VALUE_TYPE},{{{}}}}}",
                parse_usize(&reference.text, "a cell <r>")?
            )),
            (None, None) => None,
            (Some(_), Some(_)) => bail!("a cell spells both <d> and <r>"),
        };
        if let Some(record) = detail_record {
            mask |= 1 << 2;
            members.push(',');
            members.push_str(&record);
        }
        if let Some(detail_parameter) = detail_parameter {
            mask |= 1 << 3;
            members.push(',');
            members.push_str(&quote(&detail_parameter.text));
        }
        if let Some(picture_parameter) = picture_parameter {
            mask |= 1 << 6;
            members.push(',');
            members.push_str(&quote(&picture_parameter.text));
        }
        let text_member = match (text, formatted, parameter) {
            (None, None, None) => None,
            (Some(text), None, None) => Some((localized_items(text, "tl")?, None)),
            (None, Some(text), None) => Some((
                localized_items_stripped(text, "tfl")?,
                Some(localized_items(text, "tfl")?),
            )),
            (None, None, Some(parameter)) => {
                Some((format!("{{1,1,{{\"\",{}}}}}", quote(&parameter.text)), None))
            }
            _ => bail!("a cell spells more than one of <tl>, <tfl> and <parameter>"),
        };
        if let Some((items, _)) = &text_member {
            mask |= 1 << 4;
            members.push(',');
            members.push_str(items);
        }
        if let Some(note) = note {
            mask |= 1 << 5;
            members.push(',');
            members.push_str(&self.note(note)?);
        }
        if let Some((_, formatted)) = &text_member {
            match formatted {
                None => members.push_str(",0"),
                Some(items) => members.push_str(&format!(",1,{{1,{items},1}}")),
            }
        }
        out.record(&format!("{{{mask},{format}{members}}}"));
        Ok(())
    }

    fn note(&mut self, note: &Node) -> Result<String> {
        note.only_children(
            &[
                "drawingType",
                "id",
                "formatIndex",
                "text",
                "beginRow",
                "beginRowOffset",
                "endRow",
                "endRowOffset",
                "beginColumn",
                "beginColumnOffset",
                "endColumn",
                "endColumnOffset",
                "autoSize",
                "pictureSize",
            ],
            "note",
        )?;
        if note.text_of("drawingType") != Some("Comment") {
            bail!("a cell <note> is not a Comment");
        }
        if note.text_of("id").is_some_and(|id| id != "0") {
            bail!("a cell <note> carries an id");
        }
        if note
            .text_of("pictureSize")
            .is_some_and(|size| size != "Stretch")
        {
            bail!("a cell <note> sizes a picture");
        }
        let format = required_usize(note, "formatIndex", "note")?;
        let format = self.format_ref(format, "a note")?;
        if format == 0 {
            bail!("a cell <note> names no format");
        }
        let text = note
            .child("text")
            .ok_or_else(|| anyhow!("a cell <note> has no <text>"))?;
        let items = localized_items(text, "note")?;
        if items == "{1,0}" {
            bail!("a cell <note> has an empty text");
        }
        let auto_size = parse_bool(required_text(note, "autoSize", "note")?, "<note><autoSize>")?;
        Ok(format!(
            "{items},1,{{{{16,{format},{items},0}},6,{},{},{},{},{},{},{},{},0,{}}}",
            required_i64(note, "beginColumn", "note")?,
            required_i64(note, "beginRow", "note")?,
            required_i64(note, "beginColumnOffset", "note")?,
            required_i64(note, "beginRowOffset", "note")?,
            required_i64(note, "endColumn", "note")?,
            required_i64(note, "endRow", "note")?,
            required_i64(note, "endColumnOffset", "note")?,
            required_i64(note, "endRowOffset", "note")?,
            u8::from(auto_size)
        ))
    }

    // -- column sets -------------------------------------------------------

    fn column_sets(&mut self) -> Result<String> {
        let document = self.document;
        let mut default_set = None;
        let mut additional = Vec::new();
        for set in &document.column_sets {
            set.only_children(&["id", "formatIndex", "size", "columnsItem"], "columns")?;
            match set.text_of("id") {
                None => {
                    if default_set.replace(*set).is_some() {
                        bail!("the document spells two <columns> without an <id>");
                    }
                    if !additional.is_empty() {
                        bail!("the default <columns> follows an identified one");
                    }
                }
                Some(_) => additional.push(*set),
            }
        }
        let default_set =
            default_set.ok_or_else(|| anyhow!("the document spells no default <columns>"))?;
        let mut text = self.column_set_record(default_set, None)?;
        let height = document.height.unwrap_or(0);
        if document.vg_rows.unwrap_or(0) != height {
            bail!(
                "<vgRows> {:?} disagrees with <height> {height}",
                document.vg_rows
            );
        }
        text.push_str(&format!(",{height},{}", additional.len()));
        let mut ids = Vec::with_capacity(additional.len());
        for set in &additional {
            let id = uuid_text(set.text_of("id").unwrap_or_default(), "a <columns><id>")?;
            text.push(',');
            text.push_str(&self.column_set_record(set, Some(&id))?);
            ids.push(id);
        }
        // Rows that name a column set, in row order.
        let mut pairs = Vec::new();
        for item in &document.rows {
            let index = required_usize(item, "index", "rowsItem")?;
            let index_to = optional_usize(item, "indexTo", "rowsItem")?.unwrap_or(index);
            let Some(row) = item.child("row") else {
                continue;
            };
            let Some(columns_id) = row.text_of("columnsID") else {
                continue;
            };
            let columns_id = uuid_text(columns_id, "a <row><columnsID>")?;
            let set = ids.iter().position(|id| *id == columns_id).ok_or_else(|| {
                anyhow!("a row names column set {columns_id}, which the document does not spell")
            })?;
            for row_index in index..=index_to {
                pairs.push(format!("{row_index},{set}"));
            }
        }
        text.push_str(&format!(",{}", pairs.len()));
        for pair in pairs {
            text.push(',');
            text.push_str(&pair);
        }
        let mut out = Out::default();
        out.record(&text);
        Ok(out.text)
    }

    fn column_set_record(&mut self, set: &Node, id: Option<&str>) -> Result<String> {
        let size = required_usize(set, "size", "columns")?;
        let format = optional_usize(set, "formatIndex", "columns")?.unwrap_or(0);
        let format = self.format_ref(format, "a <columns>")?;
        let items = set.children_named("columnsItem").collect::<Vec<_>>();
        let mut record = format!(
            "{{{size},{format},{},{}",
            id.unwrap_or(NIL_UUID),
            items.len()
        );
        for item in items {
            item.only_children(&["index", "column"], "columnsItem")?;
            let index = required_i64(item, "index", "columnsItem")?;
            let column = item
                .child("column")
                .ok_or_else(|| anyhow!("<columnsItem> {index} has no <column>"))?;
            column.only_children(&["formatIndex"], "column")?;
            let format = optional_usize(column, "formatIndex", "column")?.unwrap_or(0);
            let format = self.format_ref(format, "a <column>")?;
            record.push_str(&format!(",{index},{format}"));
        }
        record.push('}');
        Ok(record)
    }

    // -- drawings ----------------------------------------------------------

    fn drawings(&mut self) -> Result<String> {
        let document = self.document;
        let mut last_id = 0usize;
        let mut records = Vec::with_capacity(document.drawings.len());
        for drawing in &document.drawings {
            let (record, id) = self.drawing(drawing)?;
            last_id = last_id.max(id);
            records.push(record);
        }
        let mut out = Out::default();
        out.raw(&format!("{last_id},{}", records.len()));
        for record in records {
            out.comma();
            out.record(&record);
        }
        Ok(out.text)
    }

    fn drawing(&mut self, drawing: &Node) -> Result<(String, usize)> {
        drawing.only_children(
            &[
                "drawingType",
                "id",
                "formatIndex",
                "text",
                "parameter",
                "value",
                "detailParameter",
                "beginRow",
                "beginRowOffset",
                "endRow",
                "endRowOffset",
                "beginColumn",
                "beginColumnOffset",
                "endColumn",
                "endColumnOffset",
                "autoSize",
                "pictureSize",
                "zOrder",
                "pictureIndex",
                "object",
            ],
            "drawing",
        )?;
        let kind = required_text(drawing, "drawingType", "drawing")?;
        let id = required_usize(drawing, "id", "drawing")?;
        let format = required_usize(drawing, "formatIndex", "drawing")?;
        let format = self.format_ref(format, "a <drawing>")?;
        let mut mask = 0u32;
        let mut members = String::new();
        if let Some(value) = drawing.child("value") {
            if value.xsi_type() != Some("xs:string") {
                bail!("a drawing <value> is not xs:string");
            }
            mask |= 1 << 1;
            members.push_str(&format!(",{{\"S\",{}}}", quote(&value.text)));
        }
        if let Some(detail_parameter) = drawing.child("detailParameter") {
            mask |= 1 << 3;
            members.push(',');
            members.push_str(&quote(&detail_parameter.text));
        }
        match (drawing.child("text"), drawing.child("parameter")) {
            (Some(text), None) => {
                mask |= 1 << 4;
                members.push(',');
                members.push_str(&localized_items(text, "drawing text")?);
                members.push_str(",0");
            }
            (None, Some(parameter)) => {
                mask |= 1 << 4;
                members.push_str(&format!(",{{1,1,{{\"\",{}}}}},0", quote(&parameter.text)));
            }
            (None, None) => {}
            (Some(_), Some(_)) => bail!("a drawing spells both <text> and <parameter>"),
        }
        let geometry = format!(
            "{},{},{},{},{},{},{},{}",
            required_i64(drawing, "beginColumn", "drawing")?,
            required_i64(drawing, "beginRow", "drawing")?,
            required_i64(drawing, "beginColumnOffset", "drawing")?,
            required_i64(drawing, "beginRowOffset", "drawing")?,
            required_i64(drawing, "endColumn", "drawing")?,
            required_i64(drawing, "endRow", "drawing")?,
            required_i64(drawing, "endColumnOffset", "drawing")?,
            required_i64(drawing, "endRowOffset", "drawing")?,
        );
        let auto_size = u8::from(parse_bool(
            required_text(drawing, "autoSize", "drawing")?,
            "<drawing><autoSize>",
        )?);
        let picture_size = required_text(drawing, "pictureSize", "drawing")?;
        let head = format!("{{{mask},{format}{members}}}");
        let record = match kind {
            "Picture" => {
                // EDT omits the index of an empty picture. Its stored record
                // uses zero, which the configuration exporter spells out.
                let picture = optional_usize(drawing, "pictureIndex", "drawing")?.unwrap_or(0);
                let picture = if picture == 0 {
                    0
                } else {
                    self.picture_ref(picture - 1)? + 1
                };
                let size = match picture_size {
                    "RealSize" => 0,
                    "Stretch" => 1,
                    "Proportionally" => 2,
                    "Tile" => 3,
                    "AutoSize" => 4,
                    "ByFontSize" => 7,
                    other => bail!("a picture drawing's <pictureSize> {other} has no stored code"),
                };
                format!("{{{head},5,{geometry},{id},{picture},{size},{auto_size}}}")
            }
            "Chart" | "GanttChart" => {
                if picture_size != "Stretch"
                    || auto_size != 0
                    || drawing.child("pictureIndex").is_some()
                {
                    bail!("a {kind} drawing spells a picture");
                }
                let object = drawing
                    .child("object")
                    .ok_or_else(|| anyhow!("a {kind} drawing has no <object>"))?;
                let (type_uuid, chart) = self.chart(object, kind == "GanttChart")?;
                format!("{{{head},10,{geometry},{id},{type_uuid},{chart},0}}")
            }
            other => {
                let Some(code) = ibcmd_moxel::moxel_shape_code(other) else {
                    bail!("a {other} drawing has no writer");
                };
                if picture_size != "Stretch" || drawing.child("pictureIndex").is_some() {
                    bail!("a {kind} drawing spells a picture");
                }
                format!("{{{head},{code},{geometry},{id},{auto_size}}}")
            }
        };
        if kind != "Chart" && kind != "GanttChart" && drawing.child("object").is_some() {
            bail!("a {kind} drawing carries an <object>");
        }
        Ok((record, id))
    }

    /// A chart drawing's object, written by the form chart codec: the same
    /// serialization a `Chart`/`GanttChart` form attribute stores, whose
    /// `<Settings>` spells the chart one namespace level deeper (`d4p1`
    /// where the template's `<object>` sits at `d3p1`). The template keeps
    /// the chart's own members -- `{11},{74,…}` for a chart, `{19,…}` for a
    /// Gantt chart -- in one more pair of braces.
    fn chart(&self, object: &Node, gantt: bool) -> Result<(&'static str, String)> {
        const CHART_TYPE: &str = "a8b97779-1a4b-4059-b09c-807f86d2a461";
        const GANTT_CHART_TYPE: &str = "e5fdc112-5c84-4a16-9728-72b85692b6e2";
        const CHART_VALUE: &str = "{0,1,\"Chart\",{\"#\",3543ef08-3316-4f7e-9447-0cd0a1cbf1d5,";
        const GANTT_CHART_VALUE: &str =
            "{0,1,\"GanttChart\",{\"#\",3a6e63bf-16aa-42eb-b48c-2fff9670ad2f,";
        let expected = if gantt {
            "d3p1:GanttChart"
        } else {
            "d3p1:Chart"
        };
        if object.xsi_type() != Some(expected) {
            bail!("a chart drawing's <object> is not {expected}");
        }
        let raw = self
            .document
            .source_text
            .get(object.span.0..object.span.1)
            .ok_or_else(|| anyhow!("a chart drawing's <object> has no source span"))?;
        let settings = deepen_generated_prefixes(raw)?;
        // The chart codec spells a configuration style colour by its uuid
        // (`0:<uuid>`, what it stores as `{3,3,{0,<uuid>}}`); the name is
        // resolved here, against the configuration the loader reads.
        let settings = self.resolve_chart_style_items(&settings)?;
        let settings = settings
            .strip_prefix("<object ")
            .and_then(|rest| rest.strip_suffix("</object>"))
            .map(|body| format!("<Settings {body}</Settings>"))
            .ok_or_else(|| anyhow!("a chart drawing's <object> is not one element"))?;
        let (value, head) = if gantt {
            (
                crate::compiler::bodies::form_chart::gantt_chart_value(
                    &settings,
                    crate::compiler::bodies::form_chart::ChartHost::SpreadsheetTemplate,
                )?,
                GANTT_CHART_VALUE,
            )
        } else {
            (
                crate::compiler::bodies::form_chart::chart_value(
                    &settings,
                    crate::compiler::bodies::form_chart::ChartHost::SpreadsheetTemplate,
                )?,
                CHART_VALUE,
            )
        };
        let members = value
            .strip_prefix(head)
            .and_then(|rest| rest.strip_suffix("}}"))
            .ok_or_else(|| anyhow!("the chart codec wrote an unexpected value"))?;
        let field = format!("{{{members}}}");
        // The chart has to read back into the very element it came from,
        // through the template exporter's own chart reader.
        let object_refs = match self.source {
            Some(source) => source.moxel_object_refs()?,
            None => std::collections::BTreeMap::new(),
        };
        let rendered = ibcmd_moxel::render_moxel_chart_object_xml(&field, gantt, &object_refs)
            .ok_or_else(|| anyhow!("the exporter cannot read back the chart the writer built"))?;
        let significant = |text: &str| {
            text.lines()
                .map(|line| {
                    line.trim_start_matches([' ', '\t'])
                        .trim_end_matches('\r')
                        .to_string()
                })
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
        };
        let expected = significant(raw);
        let actual = significant(&rendered);
        if expected != actual {
            let at = expected
                .iter()
                .zip(&actual)
                .position(|(left, right)| left != right)
                .unwrap_or_else(|| expected.len().min(actual.len()));
            bail!(
                "the chart does not export back to its own XML: line {} would read {:?} where the source reads {:?}",
                at + 1,
                actual.get(at).map(String::as_str).unwrap_or("<end>"),
                expected.get(at).map(String::as_str).unwrap_or("<end>"),
            );
        }
        Ok((if gantt { GANTT_CHART_TYPE } else { CHART_TYPE }, field))
    }

    /// Every `style:<name>` element text naming a configuration style item,
    /// rewritten as `0:<uuid>`.
    fn resolve_chart_style_items(&self, xml: &str) -> Result<String> {
        const HEAD: &str = ">style:";
        let Some(source) = self.source else {
            return Ok(xml.to_string());
        };
        let mut out = String::with_capacity(xml.len());
        let mut rest = xml;
        while let Some(at) = rest.find(HEAD) {
            out.push_str(&rest[..=at]);
            let tail = &rest[at + 1..];
            let end = tail
                .find('<')
                .ok_or_else(|| anyhow!("a chart colour is not closed"))?;
            let name = &tail["style:".len()..end];
            match source.resolve_style_item_uuid(&format!("StyleItem.{name}")) {
                Ok(uuid) if ibcmd_1c_vocab::style_item::color_by_name(name).is_none() => {
                    out.push_str(&format!("0:{}", uuid.to_ascii_lowercase()));
                }
                _ => out.push_str(&tail[..end]),
            }
            rest = &tail[end..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn picture_ref(&mut self, xml_index: usize) -> Result<usize> {
        if xml_index >= self.document.pictures.len() {
            bail!(
                "a reference names picture {xml_index}, and the document spells {}",
                self.document.pictures.len()
            );
        }
        Ok(self.pictures.intern(xml_index))
    }

    // -- groups ------------------------------------------------------------

    fn groups(&mut self) -> Result<String> {
        let document = self.document;
        let row_groups = group_records(&document.row_groups, "vg")?;
        let column_groups = group_records(&document.column_groups, "hg")?;
        let levels = document
            .row_groups
            .iter()
            .enumerate()
            .map(|(index, _)| row_groups.levels[index] + 1)
            .max()
            .unwrap_or(0);
        match document.vg_levels {
            Some(declared) if declared != levels => {
                bail!("<vgLevels> {declared} disagrees with the groups' nesting depth {levels}")
            }
            None if levels > 0 => bail!("the document groups rows and spells no <vgLevels>"),
            _ => {}
        }
        let mut out = Out::default();
        out.raw(&row_groups.records.len().to_string());
        for record in &row_groups.records {
            out.comma();
            out.record(record);
            out.raw(",-1");
        }
        out.comma();
        out.raw(&column_groups.records.len().to_string());
        for record in &column_groups.records {
            out.comma();
            out.record(record);
            out.raw(",-1");
        }
        out.comma();
        out.raw(&document.vertical_page_breaks.len().to_string());
        for position in &document.vertical_page_breaks {
            out.comma();
            out.raw(&position.to_string());
        }
        out.raw(",0"); // Horizontal page breaks.
        Ok(out.text)
    }

    // -- merges ------------------------------------------------------------

    fn merges(&mut self) -> Result<String> {
        let document = self.document;
        // (row, column, record, list)
        let mut regions: Vec<(i64, i64, String, usize)> = Vec::new();
        for (nodes, kind, tag) in [
            (&document.merges, 0, "merge"),
            (&document.vertical_unmerges, 2, "verticalUnmerge"),
            (&document.horizontal_unmerges, 1, "horizontalUnmerge"),
        ] {
            for node in nodes.iter() {
                node.only_children(&["r", "c", "w", "h", "columnsID"], tag)?;
                let row = required_i64(node, "r", tag)?;
                let column = required_i64(node, "c", tag)?;
                let width = node
                    .text_of("w")
                    .map(|text| parse_i64(text, "<w>"))
                    .transpose()?
                    .unwrap_or(0);
                let height = node
                    .text_of("h")
                    .map(|text| parse_i64(text, "<h>"))
                    .transpose()?
                    .unwrap_or(0);
                let columns_id = node
                    .text_of("columnsID")
                    .map(|text| uuid_text(text, "a merge's <columnsID>"))
                    .transpose()?;
                let (list, record) = match (row < 0, column < 0) {
                    (false, false) => {
                        if columns_id.is_some() {
                            bail!("a cell-range <{tag}> names a column set");
                        }
                        (
                            0,
                            format!(
                                "{{{column},{row},{},{},{kind}}}",
                                column + width,
                                row + height
                            ),
                        )
                    }
                    (false, true) => {
                        if columns_id.is_some() || kind != 0 {
                            bail!("a row-range <{tag}> spells what no stored row merge carries");
                        }
                        (
                            1,
                            format!("{{{column},{row},{},{},0}}", column + width, row + height),
                        )
                    }
                    (true, false) => {
                        if kind != 0 {
                            bail!("a column-range <{tag}> has no stored form");
                        }
                        (
                            2,
                            format!(
                                "{{{column},{row},{},{},0,{}}}",
                                column + width,
                                row + height,
                                columns_id.as_deref().unwrap_or(NIL_UUID)
                            ),
                        )
                    }
                    (true, true) => bail!("a <{tag}> spans neither a row nor a column"),
                };
                regions.push((row, column, record, list));
            }
        }
        // Each list is kept sorted by its top-left corner, row first; equal
        // corners keep the XML order (merges, then vertical unmerges, then
        // horizontal ones).
        regions.sort_by_key(|(row, column, _, _)| (*row, *column));
        let mut out = Out::default();
        for list in 0..3 {
            if list > 0 {
                out.comma();
            }
            let entries = regions
                .iter()
                .filter(|(_, _, _, owner)| *owner == list)
                .collect::<Vec<_>>();
            let mut record = format!("{{{}", entries.len());
            for (_, _, entry, _) in entries {
                record.push(',');
                record.push_str(entry);
            }
            record.push('}');
            out.record(&record);
        }
        Ok(out.text)
    }

    // -- named items -------------------------------------------------------

    fn named_items(&mut self) -> Result<String> {
        let document = self.document;
        let mut record = format!("{{{}", document.named_items.len());
        for item in &document.named_items {
            let name = required_text(item, "name", "namedItem")?;
            match item.xsi_type() {
                Some("NamedItemCells") => {
                    item.only_children(&["name", "area"], "namedItem")?;
                    let area = item
                        .child("area")
                        .ok_or_else(|| anyhow!("<namedItem> {name} has no <area>"))?;
                    record.push_str(&format!(",{},{{1,{},0}}", quote(name), area_record(area)?));
                }
                Some("NamedItemDrawing") => {
                    item.only_children(&["name", "drawingID"], "namedItem")?;
                    let id = required_usize(item, "drawingID", "namedItem")?;
                    record.push_str(&format!(",{},{{2,{id},0}}", quote(name)));
                }
                other => bail!("a <namedItem> of type {other:?} has no writer"),
            }
        }
        record.push('}');
        let mut out = Out::default();
        out.record(&record);
        Ok(out.text)
    }

    // -- print settings ----------------------------------------------------

    fn print_properties(&mut self) -> Result<String> {
        let Some(settings) = self.document.print_settings else {
            let mut out = Out::default();
            out.record(
                "{{0,6,6,{\"N\",1000},7,{\"N\",1000},8,{\"N\",1000},9,{\"N\",1000},10,{\"N\",1000},11,{\"N\",1000}}}",
            );
            return Ok(out.text);
        };
        let mut entries: Vec<(usize, String)> = Vec::new();
        for member in &settings.children {
            let value = member.text.as_str();
            let what = format!("<printSettings><{}>", member.name);
            let (key, stored) = match member.name.as_str() {
                "paper" => (0, number(value, &what)?),
                "pageSize" => (0, format!("{{\"S\",{}}}", quote(value))),
                "pageOrientation" => (
                    1,
                    match value {
                        "Portrait" => "{\"N\",1}".to_string(),
                        "Landscape" => "{\"N\",2}".to_string(),
                        other => bail!("{what} {other} has no stored code"),
                    },
                ),
                "scale" => (2, number(value, &what)?),
                "collate" => (3, flag(value, &what)?),
                "copies" => (4, number(value, &what)?),
                "perPage" => (5, number(value, &what)?),
                "topMargin" => (6, number(value, &what)?),
                "leftMargin" => (7, number(value, &what)?),
                "bottomMargin" => (8, number(value, &what)?),
                "rightMargin" => (9, number(value, &what)?),
                "headerSize" => (10, number(value, &what)?),
                "footerSize" => (11, number(value, &what)?),
                "fitToPage" => (12, flag(value, &what)?),
                "blackAndWhite" => (13, flag(value, &what)?),
                "printerName" => (14, format!("{{\"S\",{}}}", quote(value))),
                "paperSource" => (15, number(value, &what)?),
                "pageWidth" => (16, decimal(value, &what)?),
                "pageHeight" => (17, decimal(value, &what)?),
                "duplexType" => (
                    19,
                    match value {
                        "None" => "{\"N\",1}".to_string(),
                        "FlipPagesLeft" => "{\"N\",2}".to_string(),
                        "UsePrinterSettings" => "{\"N\",4}".to_string(),
                        other => bail!("{what} {other} has no stored code"),
                    },
                ),
                "pagePlacementAlternation" => (
                    20,
                    match value {
                        "Auto" => "{\"N\",0}".to_string(),
                        other => bail!("{what} {other} has no stored code"),
                    },
                ),
                "firstPageNumber" => (21, number(value, &what)?),
                other => bail!("<printSettings><{other}> has no writer"),
            };
            if entries.iter().any(|(existing, _)| *existing == key) {
                bail!("{what} is spelled twice");
            }
            entries.push((key, stored));
        }
        entries.sort_by_key(|(key, _)| *key);
        let mut record = format!("{{{{0,{}", entries.len());
        for (key, stored) in entries {
            record.push_str(&format!(",{key},{stored}"));
        }
        record.push_str("}}");
        let mut out = Out::default();
        out.record(&record);
        Ok(out.text)
    }

    fn print_area(&mut self) -> Result<String> {
        let mut out = Out::default();
        match self.document.print_area {
            None => out.record(&format!("{{0,-1,-1,-1,-1,{NIL_UUID}}}")),
            Some(area) => out.record(&area_record(area)?),
        }
        Ok(out.text)
    }

    /// The ten scalars behind the print area: the repeated rows, two zeros
    /// and the group/header colour slots.
    fn scalars(&mut self) -> Result<String> {
        let repeat_rows = match self.document.repeat_rows {
            None => "0,0,0,0".to_string(),
            Some(area) => repeat_rows_slots(area)?,
        };
        let defaults = [
            "style:FormBackColor",
            "style:FormTextColor",
            "style:FormBackColor",
            "style:FormTextColor",
        ];
        let mut slots = Vec::with_capacity(4);
        for (role, default) in defaults.iter().enumerate() {
            let slot = match self.document.group_colors[role] {
                Some(node) => self.color_slot(node, &node.text)?,
                None => self.palette_slot_for_spelling(default, None)?,
            };
            slots.push(slot.to_string());
        }
        Ok(format!("{repeat_rows},0,0,{}", slots.join(",")))
    }

    // -- formats -----------------------------------------------------------

    fn format_table(&mut self) -> Result<String> {
        // Formats nothing names follow the named ones in XML order; the default
        // format is written ahead of the table and is not one of them.
        for index in 1..=self.document.formats.len() {
            if Some(index) != self.document.default_format_index {
                self.formats.intern(index);
            }
        }
        let mut out = Out::default();
        let mut position = 0usize;
        let mut records = Vec::new();
        while position < self.formats.order.len() {
            let xml_index = self.formats.order[position];
            let node = self.document.formats[xml_index - 1];
            // The exporter reads a drawing's format as a drawing format only
            // while it carries no width.
            let drawing =
                self.drawing_formats.contains(&xml_index) && node.child("width").is_none();
            records.push(self.format_record(node, drawing)?);
            position += 1;
        }
        out.raw(&records.len().to_string());
        for record in records {
            out.comma();
            out.record(&record);
        }
        Ok(out.text)
    }

    /// One format record: `{mask, members in bit order}`.
    fn format_record(&mut self, node: &Node, drawing: bool) -> Result<String> {
        let mut members: Vec<(u32, String)> = Vec::new();
        let mut put = |bit: u32, value: String| members.push((bit, value));
        for member in &node.children {
            let text = member.text.as_str();
            let what = format!("<format><{}>", member.name);
            match member.name.as_str() {
                "font" => {
                    let index = parse_usize(text, &what)?;
                    if index >= self.document.fonts.len() {
                        bail!("{what} names font {index} of {}", self.document.fonts.len());
                    }
                    put(0, self.fonts.intern(index).to_string());
                }
                // A drawing's format spends members 1, 3 and 4 on its own
                // border, the packed `drawingHave*Border` flags and `print`.
                "border" if !drawing => {
                    let line = self.line_ref(text, &what)?;
                    for bit in 1..=4 {
                        put(bit, line.to_string());
                    }
                }
                "leftBorder" if !drawing => put(1, self.line_ref(text, &what)?.to_string()),
                "topBorder" => put(2, self.line_ref(text, &what)?.to_string()),
                "rightBorder" if !drawing => put(3, self.line_ref(text, &what)?.to_string()),
                "bottomBorder" if !drawing => put(4, self.line_ref(text, &what)?.to_string()),
                "drawingBorder" if drawing => put(1, self.line_ref(text, &what)?.to_string()),
                "drawingHaveLeftBorder"
                | "drawingHaveTopBorder"
                | "drawingHaveRightBorder"
                | "drawingHaveBottomBorder"
                    if drawing => {}
                "print" if drawing => put(
                    4,
                    if parse_bool(text, &what)? { "0" } else { "1" }.to_string(),
                ),
                "borderColor" => put(5, self.color_slot(member, text)?.to_string()),
                "height" => put(6, parse_i64(text, &what)?.to_string()),
                "width" => put(7, parse_usize(text, &what)?.to_string()),
                "horizontalAlignment" => put(
                    8,
                    match text {
                        "Left" => "0",
                        "Right" => "2",
                        "Justify" => "4",
                        "Auto" => "5",
                        "Center" => "6",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "verticalAlignment" => put(
                    9,
                    match text {
                        "Top" => "0",
                        "Center" => "24",
                        "Bottom" => "8",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "textColor" => put(10, self.color_slot(member, text)?.to_string()),
                "backColor" => put(11, self.color_slot(member, text)?.to_string()),
                "pattern" => put(12, pattern_code(text, &what)?.to_string()),
                "patternColor" => put(13, self.color_slot(member, text)?.to_string()),
                "textPlacement" => put(
                    14,
                    match text {
                        "Auto" => "0",
                        "Cut" => "1",
                        "Block" => "2",
                        "Wrap" => "3",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "fillType" => put(
                    15,
                    match text {
                        "Text" => "0",
                        "Parameter" => "1",
                        "Template" => "2",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "protection" => put(
                    16,
                    if parse_bool(text, &what)? { "0" } else { "1" }.to_string(),
                ),
                "hidden" => put(17, u8::from(parse_bool(text, &what)?).to_string()),
                "textOrientation" => put(18, parse_usize(text, &what)?.to_string()),
                "detailsUse" => put(
                    19,
                    match text {
                        "Cell" => "0",
                        "Row" => "1",
                        "WithoutProcessing" => "2",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "bySelectedColumns" => put(20, u8::from(parse_bool(text, &what)?).to_string()),
                "markNegatives" => put(21, u8::from(parse_bool(text, &what)?).to_string()),
                "containsValue" => put(22, u8::from(parse_bool(text, &what)?).to_string()),
                "valueType" => {
                    let entry = self.value_type_entry(member)?;
                    put(23, self.value_types.intern(entry).to_string());
                }
                "format" => {
                    let entry = localized_items(member, "format")?;
                    put(24, self.number_formats.intern(entry).to_string());
                }
                "controlType" => {
                    let entry = uuid_text(text, &what)?;
                    put(25, self.control_types.intern(entry).to_string());
                }
                "hyperLink" => put(26, u8::from(parse_bool(text, &what)?).to_string()),
                "autoMarkIncomplete" => put(28, u8::from(parse_bool(text, &what)?).to_string()),
                "markIncomplete" => {
                    if parse_bool(text, &what)? {
                        bail!("{what} true has no stored code");
                    }
                    put(29, "0".to_string());
                }
                "indent" => put(30, parse_usize(text, &what)?.to_string()),
                "autoIndent" => put(31, parse_usize(text, &what)?.to_string()),
                "editFormat" => {
                    let entry = localized_items(member, "editFormat")?;
                    put(32, self.number_formats.intern(entry).to_string());
                }
                "columnSizeChange" => put(
                    33,
                    match text {
                        "Normal" => "0",
                        "QuickChange" => "1",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "mask" => {
                    let entry = localized_items(member, "mask")?;
                    put(34, self.masks.intern(entry).to_string());
                }
                "picIndex" => {
                    let index = parse_usize(text, &what)?;
                    let stored = if index == 0 {
                        0
                    } else {
                        self.picture_ref(index - 1)? + 1
                    };
                    put(35, stored.to_string());
                }
                "picHorizontalAlignment" => put(
                    36,
                    match text {
                        "Left" => "0",
                        "Right" => "2",
                        "Auto" => "5",
                        "Center" => "6",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "picVerticalAlignment" => put(
                    37,
                    match text {
                        "Top" => "0",
                        "Center" => "24",
                        "Bottom" => "8",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "pictureSizeMode" => put(
                    38,
                    match text {
                        "RealSize" => "0",
                        "Stretch" => "1",
                        "Proportionally" => "2",
                        "AutoSize" => "4",
                        "ByFontSize" => "7",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "textPosition" => put(
                    39,
                    match text {
                        "Left" => "0",
                        "Right" => "1",
                        "Top" => "2",
                        "Bottom" => "3",
                        "OnTop" => "4",
                        "Auto" => "5",
                        other => bail!("{what} {other} has no stored code"),
                    }
                    .to_string(),
                ),
                "autoWidthCalculation" => put(40, u8::from(parse_bool(text, &what)?).to_string()),
                "widthWeightFactor" => put(41, parse_usize(text, &what)?.to_string()),
                "leftMargin" => put(42, parse_usize(text, &what)?.to_string()),
                "topMargin" => put(43, parse_usize(text, &what)?.to_string()),
                "rightMargin" => put(44, parse_usize(text, &what)?.to_string()),
                "bottomMargin" => put(45, parse_usize(text, &what)?.to_string()),
                other => bail!(
                    "<format><{other}> has no writer{}",
                    if drawing { " on a drawing format" } else { "" }
                ),
            }
        }
        if drawing {
            // The four packed flags share member 3.
            let flags = [
                "drawingHaveLeftBorder",
                "drawingHaveTopBorder",
                "drawingHaveRightBorder",
                "drawingHaveBottomBorder",
            ];
            let mut packed = None::<u32>;
            for (bit, tag) in flags.iter().enumerate() {
                if let Some(flag) = node.child(tag) {
                    let value = parse_bool(&flag.text, tag)?;
                    let current = packed.get_or_insert(0);
                    if value {
                        *current |= 1 << bit;
                    }
                }
            }
            if let Some(packed) = packed {
                members.push((3, packed.to_string()));
            }
        }
        members.sort_by_key(|(bit, _)| *bit);
        for pair in members.windows(2) {
            if pair[0].0 == pair[1].0 {
                bail!("a <format> spells member {} twice", pair[0].0);
            }
        }
        let mask = members
            .iter()
            .fold(0u64, |mask, (bit, _)| mask | (1u64 << bit));
        let mut record = format!("{{{mask}");
        for (_, value) in members {
            record.push(',');
            record.push_str(&value);
        }
        record.push('}');
        Ok(record)
    }

    fn line_ref(&mut self, text: &str, what: &str) -> Result<usize> {
        let index = parse_usize(text, what)?;
        if index >= self.document.lines.len() {
            bail!("{what} names line {index} of {}", self.document.lines.len());
        }
        Ok(self.lines.intern(index))
    }

    fn value_type_entry(&mut self, node: &Node) -> Result<String> {
        node.only_children(
            &[
                "Type",
                "TypeId",
                "TypeSet",
                "NumberQualifiers",
                "StringQualifiers",
                "DateQualifiers",
            ],
            "valueType",
        )?;
        let mut descriptors = Vec::new();
        let number = node.child("NumberQualifiers");
        let string = node.child("StringQualifiers");
        let date = node.child("DateQualifiers");
        for child in &node.children {
            match child.name.as_str() {
                "Type" => {
                    let spelled = child.text.trim();
                    let descriptor = match spelled {
                        "xs:boolean" => "{\"B\"}".to_string(),
                        // The unqualified descriptor is the qualifiers' own
                        // default: `Length 0`/`Variable`, `Digits 0`/`0`/`Any`.
                        "xs:string" => match string {
                            Some(qualifiers) => {
                                let length =
                                    required_usize(qualifiers, "Length", "StringQualifiers")?;
                                let allowed = match required_text(
                                    qualifiers,
                                    "AllowedLength",
                                    "StringQualifiers",
                                )? {
                                    "Fixed" => 0,
                                    "Variable" => 1,
                                    other => bail!("<AllowedLength> {other} has no stored code"),
                                };
                                if length == 0 && allowed == 1 {
                                    "{\"S\"}".to_string()
                                } else {
                                    format!("{{\"S\",{length},{allowed}}}")
                                }
                            }
                            None => "{\"S\"}".to_string(),
                        },
                        "xs:decimal" => match number {
                            Some(qualifiers) => {
                                let digits =
                                    required_usize(qualifiers, "Digits", "NumberQualifiers")?;
                                let fraction = required_usize(
                                    qualifiers,
                                    "FractionDigits",
                                    "NumberQualifiers",
                                )?;
                                let sign = match required_text(
                                    qualifiers,
                                    "AllowedSign",
                                    "NumberQualifiers",
                                )? {
                                    "Any" => 0,
                                    "Nonnegative" => 1,
                                    other => bail!("<AllowedSign> {other} has no stored code"),
                                };
                                if digits == 0 && fraction == 0 && sign == 0 {
                                    "{\"N\"}".to_string()
                                } else {
                                    format!("{{\"N\",{digits},{fraction},{sign}}}")
                                }
                            }
                            None => "{\"N\"}".to_string(),
                        },
                        "xs:dateTime" => match date {
                            Some(qualifiers) => {
                                match required_text(qualifiers, "DateFractions", "DateQualifiers")?
                                {
                                    "DateTime" => "{\"D\"}".to_string(),
                                    "Date" => "{\"D\",\"D\"}".to_string(),
                                    "Time" => "{\"D\",\"T\"}".to_string(),
                                    other => bail!("<DateFractions> {other} has no stored code"),
                                }
                            }
                            None => "{\"D\"}".to_string(),
                        },
                        other => {
                            let (prefix, name) = other
                                .split_once(':')
                                .ok_or_else(|| anyhow!("<v8:Type> {other} has no writer"))?;
                            if child.own_namespace(prefix) != Some(CURRENT_CONFIG_NS) {
                                bail!("<v8:Type> {other} is not a configuration type");
                            }
                            let source = self.source.ok_or_else(|| {
                                anyhow!("<v8:Type> {other} needs the configuration")
                            })?;
                            let type_id =
                                source.resolve_metadata_type_id(&format!("cfg:{name}"))?;
                            format!("{{\"#\",{}}}", type_id.to_ascii_lowercase())
                        }
                    };
                    descriptors.push(descriptor);
                }
                "TypeId" => {
                    descriptors.push(format!(
                        "{{\"#\",{}}}",
                        uuid_text(&child.text, "<v8:TypeId>")?
                    ));
                }
                // `<v8:TypeSet>` of all catalog references stores the built-in
                // `cfg:CatalogRef` type id, the one spelling the exporter reads
                // back (crates/ibcmd-moxel `ConfigTypeSet("CatalogRef")`).
                "TypeSet" => {
                    let spelled = child.text.trim();
                    let name = spelled.split_once(':').map(|(_, name)| name);
                    let prefix = spelled.split_once(':').map(|(prefix, _)| prefix);
                    if name != Some("CatalogRef")
                        || prefix.and_then(|prefix| child.own_namespace(prefix))
                            != Some(CURRENT_CONFIG_NS)
                    {
                        bail!("<v8:TypeSet> {spelled} has no writer");
                    }
                    descriptors.push("{\"#\",e61ef7b8-f3e1-4f4b-8ac7-676e90524997}".to_string());
                }
                _ => {}
            }
        }
        let mut entry = "{\"Pattern\"".to_string();
        for descriptor in descriptors {
            entry.push(',');
            entry.push_str(&descriptor);
        }
        entry.push('}');
        Ok(entry)
    }

    // -- colours -----------------------------------------------------------

    fn color_slot(&mut self, node: &Node, text: &str) -> Result<usize> {
        let spelled = text.trim();
        self.palette_slot_for_spelling(spelled, node.text_namespace.as_deref())
    }

    /// A report colour's slot stores the same value an explicit colour of that
    /// value stores, and only its override tells the two apart: they are two
    /// palette entries, never one.
    fn palette_slot_for_spelling(
        &mut self,
        spelled: &str,
        namespace: Option<&str>,
    ) -> Result<usize> {
        let (slot, overridden) = self.palette_entry(spelled, namespace)?;
        let key = match &overridden {
            Some(style) => format!("{slot}|{style}"),
            None => slot.clone(),
        };
        if let Some(position) = self.palette.positions.get(&key) {
            return Ok(*position);
        }
        let position = self.palette.entries.len();
        self.palette.positions.insert(key, position);
        self.palette.entries.push(slot);
        if let Some(style) = overridden {
            self.overrides.push((position, style));
        }
        Ok(position)
    }

    /// The palette slot a colour spelling stores, and the style record a
    /// report colour overrides that slot with.
    fn palette_entry(
        &self,
        spelled: &str,
        namespace: Option<&str>,
    ) -> Result<(String, Option<String>)> {
        if spelled == "auto" {
            return Ok(("{3,4,{0}}".to_string(), None));
        }
        if let Some(hex) = spelled.strip_prefix('#') {
            if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                bail!("colour {spelled} is not #RRGGBB");
            }
            let value = u32::from_str_radix(hex, 16)?;
            let (red, green, blue) = (value >> 16 & 0xff, value >> 8 & 0xff, value & 0xff);
            return Ok((
                format!("{{3,0,{{{}}}}}", red | green << 8 | blue << 16),
                None,
            ));
        }
        if let Some(name) = spelled.strip_prefix("style:") {
            if let Some((code, rgb)) = report_style_color(name) {
                return Ok((
                    format!("{{3,0,{{{rgb}}}}}"),
                    Some(format!("{{3,3,{{{code}}}}}")),
                ));
            }
            if let Some(item) = ibcmd_1c_vocab::style_item::color_by_name(name) {
                return Ok((format!("{{3,3,{{{}}}}}", item.code), None));
            }
            let source = self
                .source
                .ok_or_else(|| anyhow!("style colour {spelled} needs the configuration"))?;
            let uuid = source.resolve_style_item_uuid(&format!("StyleItem.{name}"))?;
            return Ok((format!("{{3,3,{{0,{}}}}}", uuid.to_ascii_lowercase()), None));
        }
        let Some((_, name)) = spelled.split_once(':') else {
            bail!("colour {spelled} has no writer");
        };
        match namespace {
            Some(PALETTE_COLORS_NS) => {
                let record = ibcmd_moxel::moxel_palette_color_record(name)
                    .ok_or_else(|| anyhow!("palette colour {name} has no stored code"))?;
                Ok((record, None))
            }
            Some(WEB_COLORS_NS) => {
                let code = ibcmd_moxel::moxel_web_color_code(name)
                    .ok_or_else(|| anyhow!("web colour {name} has no stored code"))?;
                Ok((format!("{{3,2,{{{code}}}}}"), None))
            }
            Some(WINDOWS_COLORS_NS) => {
                let code = ibcmd_1c_vocab::windows_color::by_name(name)
                    .ok_or_else(|| anyhow!("windows colour {name} has no stored code"))?;
                Ok((format!("{{3,1,{{{code}}}}}"), None))
            }
            _ => bail!("colour {spelled} names an unknown namespace"),
        }
    }

    fn palette_table(&self, out: &mut Out) {
        out.raw(&self.palette.entries.len().to_string());
        for entry in &self.palette.entries {
            out.comma();
            out.record(entry);
        }
    }

    fn override_table(&self, out: &mut Out) {
        let mut record = format!("{{{}", self.overrides.len());
        for (slot, style) in &self.overrides {
            record.push_str(&format!(",{slot},{style}"));
        }
        record.push('}');
        out.record(&record);
    }

    fn content_table(&self, out: &mut Out, table: ContentTable) {
        let pool = match table {
            ContentTable::NumberFormats => &self.number_formats,
            ContentTable::ValueTypes => &self.value_types,
            ContentTable::ControlTypes => &self.control_types,
            ContentTable::Masks => &self.masks,
        };
        out.raw(&pool.entries.len().to_string());
        for entry in &pool.entries {
            out.comma();
            out.record(entry);
        }
    }

    // -- fonts -------------------------------------------------------------

    fn font_table(&mut self) -> Result<String> {
        let mut out = Out::default();
        out.raw(&self.fonts.order.len().to_string());
        for position in 0..self.fonts.order.len() {
            let node = self.document.fonts[self.fonts.order[position]];
            out.comma();
            let record = self.font_record(node)?;
            out.record(&record);
        }
        Ok(out.text)
    }

    fn font_record(&self, node: &Node) -> Result<String> {
        node.only_attributes(
            &[
                "ref",
                "faceName",
                "height",
                "bold",
                "italic",
                "underline",
                "strikeout",
                "kind",
                "scale",
            ],
            "font",
        )?;
        if !node.children.is_empty() {
            bail!("a <font> has children");
        }
        let kind = node
            .attribute("kind")
            .ok_or_else(|| anyhow!("a <font> has no kind"))?;
        let height = node.attribute("height").map(font_height).transpose()?;
        let weight = node
            .attribute("bold")
            .map(|bold| parse_bool(bold, "font bold").map(|bold| if bold { 700 } else { 400 }))
            .transpose()?;
        let flag = |name: &str| -> Result<Option<u8>> {
            node.attribute(name)
                .map(|value| parse_bool(value, name).map(u8::from))
                .transpose()
        };
        let italic = flag("italic")?;
        let underline = flag("underline")?;
        let strikeout = flag("strikeout")?;
        let scale = node
            .attribute("scale")
            .map(|scale| parse_usize(scale, "font scale"))
            .transpose()?;
        let face = node.attribute("faceName");
        match kind {
            "Absolute" => {
                if node.attribute("ref").is_some() {
                    bail!("an Absolute <font> names a ref");
                }
                let (
                    Some(face),
                    Some(height),
                    Some(weight),
                    Some(italic),
                    Some(underline),
                    Some(strikeout),
                    Some(scale),
                ) = (face, height, weight, italic, underline, strikeout, scale)
                else {
                    bail!("an Absolute <font> leaves a member unspelled");
                };
                Ok(format!(
                    "{{7,0,575,{height},0,0,0,{weight},{italic},{underline},{strikeout},0,0,0,0,0,{},1,{scale}}}",
                    quote(face)
                ))
            }
            "AutoFont" => {
                for (key, _) in &node.attributes {
                    if !["kind", "height", "xmlns"].contains(&key.as_str())
                        && !key.starts_with("xmlns:")
                    {
                        bail!("attribute {key} of <AutoFont> has no writer");
                    }
                }
                Ok(match height {
                    Some(height) => format!(
                        "{{7,3,{},{height},1,100}}",
                        ibcmd_moxel::MOXCEL_FONT_HEIGHT_MASK
                    ),
                    None => "{7,3,0,1,100}".to_string(),
                })
            }
            "StyleItem" | "WindowsFont" => {
                let reference = node
                    .attribute("ref")
                    .ok_or_else(|| anyhow!("a {kind} <font> names no ref"))?;
                let (code, reference) = if kind == "WindowsFont" {
                    let index = ibcmd_moxel::moxel_system_font_index(reference)
                        .ok_or_else(|| anyhow!("system font {reference} has no stored code"))?;
                    if !reference.starts_with("sys:")
                        || node
                            .own_namespace("sys")
                            .is_some_and(|ns| ns != SYSTEM_FONTS_NS)
                    {
                        bail!("system font {reference} names an unknown namespace");
                    }
                    (1, format!("{{{index}}}"))
                } else {
                    let name = reference
                        .strip_prefix("style:")
                        .ok_or_else(|| anyhow!("style font {reference} has no writer"))?;
                    let stored =
                        match ibcmd_1c_vocab::style_item::FontDomain::MoxelBase.by_name(name) {
                            Some(item) => format!("{{{}}}", item.code),
                            None => self.named_style_font(name, reference)?,
                        };
                    (2, stored)
                };
                let mut mask = 0u32;
                let mut members = String::new();
                if let Some(height) = height {
                    mask |= 1 << 1;
                    members.push_str(&format!(",{height}"));
                }
                if let Some(weight) = weight {
                    mask |= 1 << 2;
                    members.push_str(&format!(",{weight}"));
                }
                if let Some(italic) = italic {
                    mask |= 1 << 3;
                    members.push_str(&format!(",{italic}"));
                }
                if let Some(underline) = underline {
                    mask |= 1 << 4;
                    members.push_str(&format!(",{underline}"));
                }
                if let Some(strikeout) = strikeout {
                    mask |= 1 << 5;
                    members.push_str(&format!(",{strikeout}"));
                }
                if let Some(face) = face {
                    mask |= 1;
                    members.push_str(&format!(",{}", quote(face)));
                }
                let tail = match scale {
                    Some(scale) => {
                        mask |= 1 << 9;
                        scale.to_string()
                    }
                    None => "100".to_string(),
                };
                Ok(format!("{{7,{code},{mask},{reference}{members},1,{tail}}}"))
            }
            other => bail!("a {other} <font> has no writer"),
        }
    }

    fn named_style_font(&self, name: &str, reference: &str) -> Result<String> {
        let built_in = ibcmd_1c_vocab::style_item::FontDomain::MoxelV85
            .by_name(name)
            .map(|item| item.code);
        if let Some(source) = self.source {
            match source.resolve_style_item_uuid(&format!("StyleItem.{name}")) {
                Ok(uuid) => return Ok(format!("{{0,{}}}", uuid.to_ascii_lowercase())),
                Err(error) => {
                    let missing = error
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound);
                    if !missing || built_in.is_none() {
                        return Err(error);
                    }
                }
            }
        }
        built_in
            .map(|code| format!("{{{code}}}"))
            .ok_or_else(|| anyhow!("style font {reference} needs the configuration"))
    }

    // -- lines -------------------------------------------------------------

    fn line_table(&mut self) -> Result<String> {
        let mut record = format!("{{{}", self.lines.order.len());
        for position in 0..self.lines.order.len() {
            let node = self.document.lines[self.lines.order[position]];
            node.only_attributes(&["width", "gap"], "line")?;
            node.only_children(&["style"], "line")?;
            let gap = u8::from(parse_bool(
                node.attribute("gap").unwrap_or("false"),
                "line gap",
            )?);
            let width = parse_usize(node.attribute("width").unwrap_or("0"), "line width")?;
            let Some(style) = node.child("style") else {
                if width != 0 || gap != 0 {
                    bail!("an unstyled line requires width zero and no gap");
                }
                record.push_str(&format!(",1,{{4,0,{{0}},0,0,0,{NIL_UUID},0}},0"));
                continue;
            };
            let (kind, code) = match style.xsi_type() {
                Some("v8ui:SpreadsheetDocumentCellLineType") => (
                    CELL_LINE_KIND,
                    match style.text.as_str() {
                        "None" => 0,
                        "Solid" => 1,
                        "Dotted" => 2,
                        "Double" => 3,
                        "ThinDashed" => 4,
                        "ThickDashed" => 5,
                        "LargeDashed" => 6,
                        other => bail!("cell line style {other} has no stored code"),
                    },
                ),
                Some("v8ui:SpreadsheetDocumentDrawingLineType") => (
                    DRAWING_LINE_KIND,
                    ibcmd_moxel::MOXEL_DRAWING_LINE_STYLES
                        .iter()
                        .position(|name| *name == style.text)
                        .ok_or_else(|| {
                            anyhow!("drawing line style {} has no stored code", style.text)
                        })?,
                ),
                other => bail!("a line style of type {other:?} has no writer"),
            };
            record.push_str(&format!(",1,{{4,0,{{0}},{code},{width},0,{kind},{gap}}},0"));
        }
        record.push('}');
        let mut out = Out::default();
        out.record(&record);
        Ok(out.text)
    }

    // -- pictures ----------------------------------------------------------

    fn picture_table(&mut self) -> Result<String> {
        // Pictures nothing names follow the named ones in XML order.
        for index in 0..self.document.pictures.len() {
            self.pictures.intern(index);
        }
        let mut out = Out::default();
        out.raw(&self.pictures.order.len().to_string());
        for position in 0..self.pictures.order.len() {
            let node = self.document.pictures[self.pictures.order[position]];
            out.comma();
            let record = self.picture_record(node)?;
            out.record(&record);
        }
        Ok(out.text)
    }

    /// `{4, kind, ref, "", tx, ty, t, [{payload},] 0, ""}`: kind 3 carries the
    /// picture's own bytes, 1 a reference and 0 nothing at all; `t` is 0 for
    /// `t="false"` and 1 where the attribute is absent.
    fn picture_record(&self, node: &Node) -> Result<String> {
        node.only_children(&["index", "picture"], "picture")?;
        let picture = node
            .child("picture")
            .ok_or_else(|| anyhow!("a <picture> has no body"))?;
        picture.only_attributes(&["t", "tx", "ty", "ref"], "picture")?;
        if !picture.children.is_empty() {
            bail!("a <picture> body has children");
        }
        let transparency = match picture.attribute("t") {
            Some("false") => 0,
            None => 1,
            Some(other) => bail!("a picture's t=\"{other}\" has no stored code"),
        };
        let (tx, ty) = match (picture.attribute("tx"), picture.attribute("ty")) {
            (Some(x), Some(y)) => (parse_i64(x, "picture tx")?, parse_i64(y, "picture ty")?),
            (None, None) => (-1, -1),
            _ => bail!("a picture spells one of tx and ty"),
        };
        let has_payload = !picture.text.trim().is_empty();
        match (picture.attribute("ref"), has_payload) {
            (Some(_), true) => bail!("a picture spells both a body and a ref"),
            (Some(reference), false) => {
                let reference = self.picture_reference(reference)?;
                Ok(format!(
                    "{{4,1,{reference},\"\",{tx},{ty},{transparency},0,\"\"}}"
                ))
            }
            (None, true) => Ok(format!(
                "{{4,3,{{0}},\"\",{tx},{ty},{transparency},{{{{#base64:{}}}}},0,\"\"}}",
                base64_payload(&picture.text)
            )),
            (None, false) => Ok(format!(
                "{{4,0,{{0}},\"\",{tx},{ty},{transparency},0,\"\"}}"
            )),
        }
    }

    /// A picture reference as the record stores it.
    ///
    /// `v8ui:` is shared by the platform's own pictures and a configuration's
    /// common pictures, so a declared common picture wins; a platform icon is
    /// stored by its negative code, everything else by a uuid.
    fn picture_reference(&self, reference: &str) -> Result<String> {
        let name = reference
            .strip_prefix("v8ui:")
            .ok_or_else(|| anyhow!("picture ref {reference} has no writer"))?;
        match ibcmd_metadata_blob::resolve_mxl_picture(name, self.source)? {
            ibcmd_metadata_blob::MxlPictureReference::Code(code) => Ok(format!("{{{code}}}")),
            ibcmd_metadata_blob::MxlPictureReference::Uuid(uuid) => {
                Ok(format!("{{0,{}}}", uuid.to_ascii_lowercase()))
            }
        }
    }
}

enum ContentTable {
    NumberFormats,
    ValueTypes,
    ControlTypes,
    Masks,
}

struct RowsOut {
    count: usize,
    text: String,
}

struct GroupRecords {
    records: Vec<String>,
    levels: Vec<usize>,
}

fn group_records(groups: &[&Node], tag: &str) -> Result<GroupRecords> {
    let mut ranges = Vec::with_capacity(groups.len());
    let mut records = Vec::with_capacity(groups.len());
    let mut levels = Vec::with_capacity(groups.len());
    for group in groups {
        group.only_children(&["b", "e", "t", "o", "g"], tag)?;
        let begin = required_usize(group, "b", tag)?;
        let end = optional_usize(group, "e", tag)?.unwrap_or(begin);
        // The level is the group's nesting depth among the groups before it.
        let level = ranges
            .iter()
            .filter(|(outer_begin, outer_end)| *outer_begin <= begin && end <= *outer_end)
            .count();
        let text = match group.child("t") {
            Some(text) => localized_items(text, "t")?,
            None => "{1,0}".to_string(),
        };
        let closed = match group.text_of("o") {
            Some(value) => u8::from(!parse_bool(value, "<o>")?),
            None => 0,
        };
        let group_begin = match group.text_of("g") {
            Some("Begin") => 1,
            Some(other) => bail!("<{tag}><g> {other} has no stored code"),
            None => 0,
        };
        records.push(format!(
            "{{{begin},{end},{level},{text},{closed},{group_begin}}}"
        ));
        ranges.push((begin, end));
        levels.push(level);
    }
    Ok(GroupRecords { records, levels })
}

/// `<repeatRows>`, the first four of the ten scalars behind the print area:
/// `<beginRow>,<endRow>,<beginColumn>,<endColumn>` -- the inverse of the
/// exporter's `parse_moxel_repeat_rows`, which publishes the element only for
/// a `Rows` band with a non-zero row pair and zero columns (the seven
/// documents of Документооборот КОРП 3.0.21.3 that carry one, `6/9` to
/// `19/21`, every one with `<beginColumn>0</beginColumn>` and
/// `<endColumn>0</endColumn>`). A band outside that shape would not come back
/// from the row the writer stored, so it is refused.
fn repeat_rows_slots(area: &Node) -> Result<String> {
    area.only_children(
        &["type", "beginRow", "endRow", "beginColumn", "endColumn"],
        &area.name,
    )?;
    let kind = required_text(area, "type", &area.name)?;
    ensure!(
        kind == "Rows",
        "<repeatRows> of type {kind} has no stored form: the platform keeps a Rows band"
    );
    let begin_row = required_i64(area, "beginRow", &area.name)?;
    let end_row = required_i64(area, "endRow", &area.name)?;
    let begin_column = required_i64(area, "beginColumn", &area.name)?;
    let end_column = required_i64(area, "endColumn", &area.name)?;
    ensure!(
        begin_column == 0 && end_column == 0,
        "<repeatRows> names columns {begin_column}..{end_column}, which no stored band carries"
    );
    ensure!(
        begin_row != 0 || end_row != 0,
        "<repeatRows> names no row, which the platform would not write back"
    );
    Ok(format!("{begin_row},{end_row},0,0"))
}

fn area_record(area: &Node) -> Result<String> {
    area.only_children(
        &[
            "type",
            "beginRow",
            "endRow",
            "beginColumn",
            "endColumn",
            "columnsID",
        ],
        &area.name,
    )?;
    let kind = match required_text(area, "type", &area.name)? {
        "Rows" => 1,
        "Columns" => 2,
        "Rectangle" => 3,
        other => bail!("an area of type {other} has no stored code"),
    };
    let columns_id = area
        .text_of("columnsID")
        .map(|text| uuid_text(text, "an area's <columnsID>"))
        .transpose()?;
    Ok(format!(
        "{{{kind},{},{},{},{},{}}}",
        required_i64(area, "beginColumn", &area.name)?,
        required_i64(area, "beginRow", &area.name)?,
        required_i64(area, "endColumn", &area.name)?,
        required_i64(area, "endRow", &area.name)?,
        columns_id.as_deref().unwrap_or(NIL_UUID)
    ))
}

/// A localized text list: `{1,<count>,{"<lang>","<content>"}...}`.
fn localized_items(node: &Node, owner: &str) -> Result<String> {
    let mut record = String::from("{1,");
    let items = node.children_named("item").collect::<Vec<_>>();
    if items.len() != node.children.len() {
        bail!("<{owner}> carries something other than <v8:item>");
    }
    record.push_str(&items.len().to_string());
    for item in items {
        item.only_children(&["lang", "content"], "v8:item")?;
        record.push_str(&format!(
            ",{{{},{}}}",
            quote(item.text_of("lang").unwrap_or_default()),
            quote(item.text_of("content").unwrap_or_default())
        ));
    }
    record.push('}');
    Ok(record)
}

/// The same XML one element deeper: every generated `d<N>p1` prefix becomes
/// `d<N+1>p1`, in names, declarations and the QName values that use them.
fn deepen_generated_prefixes(xml: &str) -> Result<String> {
    let bytes = xml.as_bytes();
    let mut out = String::with_capacity(xml.len() + 64);
    let mut index = 0usize;
    let mut copied = 0usize;
    while index < bytes.len() {
        let starts_word = index == 0 || !bytes[index - 1].is_ascii_alphanumeric();
        if starts_word && bytes[index] == b'd' {
            let digits_start = index + 1;
            let mut digits_end = digits_start;
            while digits_end < bytes.len() && bytes[digits_end].is_ascii_digit() {
                digits_end += 1;
            }
            if digits_end > digits_start
                && xml[digits_end..].starts_with("p1")
                && xml[digits_end + 2..]
                    .chars()
                    .next()
                    .is_some_and(|next| next == ':' || next == '=')
            {
                let depth = xml[digits_start..digits_end].parse::<usize>()?;
                out.push_str(&xml[copied..index]);
                out.push_str(&format!("d{}p1", depth + 1));
                index = digits_end + 2;
                copied = index;
                continue;
            }
        }
        index += 1;
    }
    out.push_str(&xml[copied..]);
    Ok(out)
}

/// The plain copy a formatted text stores beside its formatted one: the same
/// items with every markup tag (`<b>`, `</>`, `<colorstyle -14>`, `<color
/// #009646>`, …) taken out and the text between them kept, as all eight ERP
/// УХ documents that carry markup store it.
fn localized_items_stripped(node: &Node, owner: &str) -> Result<String> {
    let mut record = String::from("{1,");
    let items = node.children_named("item").collect::<Vec<_>>();
    if items.len() != node.children.len() {
        bail!("<{owner}> carries something other than <v8:item>");
    }
    record.push_str(&items.len().to_string());
    for item in items {
        item.only_children(&["lang", "content"], "v8:item")?;
        let content = strip_formatted_markup(item.text_of("content").unwrap_or_default())
            .with_context(|| format!("a formatted <{owner}>"))?;
        record.push_str(&format!(
            ",{{{},{}}}",
            quote(item.text_of("lang").unwrap_or_default()),
            quote(&content)
        ));
    }
    record.push('}');
    Ok(record)
}

fn strip_formatted_markup(text: &str) -> Result<String> {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        plain.push_str(&rest[..open]);
        let tag = &rest[open + 1..];
        let close = tag
            .find('>')
            .ok_or_else(|| anyhow!("markup opens a tag it never closes"))?;
        if tag[..close].contains('<') {
            bail!("markup nests a tag inside a tag");
        }
        rest = &tag[close + 1..];
    }
    plain.push_str(rest);
    Ok(plain)
}

/// A base64 body as the record stores it: the XML's own lines, each break a
/// CRLF (which the body layout then writes as CR CR LF).
fn base64_payload(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

fn typed_value(node: &Node) -> Result<String> {
    if node.is_nil() {
        if !node.children.is_empty() || !node.text.is_empty() {
            bail!("a nil value carries content");
        }
        return Ok("{\"U\"}".to_string());
    }
    let kind = node
        .xsi_type()
        .ok_or_else(|| anyhow!("a <{}> value has no xsi:type", node.name))?;
    match kind {
        "xs:string" => Ok(format!("{{\"S\",{}}}", quote(&node.text))),
        "xs:boolean" => Ok(format!(
            "{{\"B\",{}}}",
            u8::from(parse_bool(&node.text, "a boolean value")?)
        )),
        "xs:decimal" => {
            let number = node.text.trim();
            if number.is_empty()
                || !number
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || ch == '-' || ch == '.')
            {
                bail!("decimal value {number} has no stored form");
            }
            Ok(format!("{{\"N\",{number}}}"))
        }
        "xs:dateTime" => {
            let stamp = node.text.trim();
            let digits = stamp
                .chars()
                .filter(|ch| ch.is_ascii_digit())
                .collect::<String>();
            if digits.len() != 14 || stamp.len() != 19 {
                bail!("dateTime value {stamp} has no stored form");
            }
            Ok(format!("{{\"D\",{digits}}}"))
        }
        "v8:Structure" => {
            let mut record = format!("{{\"#\",{STRUCTURE_VALUE_TYPE},{{{}", node.children.len());
            for property in &node.children {
                if property.name != "Property" {
                    bail!("a Structure value carries <{}>", property.name);
                }
                let name = property
                    .attribute("name")
                    .ok_or_else(|| anyhow!("a Structure property has no name"))?;
                let value = property
                    .child("Value")
                    .ok_or_else(|| anyhow!("a Structure property has no value"))?;
                record.push_str(&format!(
                    ",{{{{\"S\",{}}},{}}}",
                    quote(name),
                    typed_value(value)?
                ));
            }
            record.push_str("}}");
            Ok(record)
        }
        "v8:Array" => {
            let mut record = format!("{{\"#\",{ARRAY_VALUE_TYPE},{{{}", node.children.len());
            for value in &node.children {
                if value.name != "Value" {
                    bail!("an Array value carries <{}>", value.name);
                }
                record.push(',');
                record.push_str(&typed_value(value)?);
            }
            record.push_str("}}");
            Ok(record)
        }
        value_list if value_list == ibcmd_schema::spreadsheet_value_list::XML_TYPE => {
            use ibcmd_schema::spreadsheet_value_list as schema;
            const CORE: &str = "http://v8.1c.ru/8.1/data/core";
            const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
            const XSD: &str = "http://www.w3.org/2001/XMLSchema";
            node.only_attributes(&["type"], "ValueListType")?;
            ensure!(
                schema::value_element_namespace_is_supported(&node.name, node.namespace.as_deref())
                    && node.type_namespace.as_deref() == Some(CORE)
                    && node.type_attribute_namespace.as_deref() == Some(XSI)
                    && node.value_list_attribute_count() == 1,
                "a ValueListType names an unknown namespace"
            );
            ensure!(node.text.trim().is_empty(), "a ValueListType carries text");
            let [value_type, last_id] = node.children.as_slice() else {
                bail!("only the measured empty ValueListType has a writer");
            };
            ensure!(
                value_type.name == schema::VALUE_TYPE_ELEMENT
                    && last_id.name == schema::LAST_ID_ELEMENT
                    && value_type.namespace.as_deref() == Some(CORE)
                    && last_id.namespace.as_deref() == Some(CORE),
                "a ValueListType has unknown members or namespaces"
            );
            value_type.only_attributes(&[], "valueType")?;
            last_id.only_attributes(&["type"], "lastId")?;
            ensure!(
                value_type.children.is_empty()
                    && value_type.text.trim().is_empty()
                    && value_type.value_list_attribute_count() == 0,
                "a typed ValueListType has no measured writer"
            );
            ensure!(
                last_id.children.is_empty()
                    && last_id.text.trim() == schema::EMPTY_LAST_ID
                    && last_id.xsi_type() == Some(schema::LAST_ID_TYPE)
                    && last_id.type_namespace.as_deref() == Some(XSD)
                    && last_id.type_attribute_namespace.as_deref() == Some(XSI)
                    && last_id.value_list_attribute_count() == 1,
                "a ValueListType lastId has no measured writer"
            );
            Ok(ibcmd_schema::spreadsheet_value_list::empty_stored_value())
        }
        other => bail!("a value of type {other} has no writer"),
    }
}

fn number(value: &str, what: &str) -> Result<String> {
    Ok(format!("{{\"N\",{}}}", parse_usize(value, what)?))
}

fn flag(value: &str, what: &str) -> Result<String> {
    Ok(format!("{{\"N\",{}}}", u8::from(parse_bool(value, what)?)))
}

fn decimal(value: &str, what: &str) -> Result<String> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        bail!("{what} {value} is not a decimal");
    }
    Ok(format!("{{\"N\",{value}}}"))
}

fn font_height(text: &str) -> Result<String> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, "0"));
    let whole = parse_usize(whole, "font height")?;
    if fraction.len() != 1 || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        bail!("font height {text} has no stored form");
    }
    Ok((whole * 10 + (fraction.as_bytes()[0] - b'0') as usize).to_string())
}

fn pattern_code(text: &str, what: &str) -> Result<usize> {
    match text {
        "Solid" => Ok(0),
        "WithoutPattern" => Ok(255),
        other => other
            .strip_prefix("Pattern")
            .and_then(|number| number.parse::<usize>().ok())
            .filter(|number| (1..=18).contains(number))
            .ok_or_else(|| anyhow!("{what} {other} has no stored code")),
    }
}

/// The report colours: the slot stores the colour's own value and an
/// override names the style. Every override of both corpora pairs each code
/// with exactly this value.
fn report_style_color(name: &str) -> Option<(i32, u32)> {
    Some(match name {
        "ReportHeaderBackColor" => (-25, 12_971_252),
        "ReportGroup1BackColor" => (-26, 14_217_976),
        "ReportGroup2BackColor" => (-27, 15_530_491),
        "ReportLineColor" => (-28, 8_765_644),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandy_brown_native_xml(platform: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/1c-fixtures/coverage")
                .join(platform)
                .join("corpus-spreadsheet-facets/native/CommonTemplates/CovSheetSandyBrown/Ext/Template.xml"),
        )
        .unwrap()
    }

    #[test]
    fn sandy_brown_native_xml_compiles_to_the_measured_web_ordinal() {
        // The body reader emits the 8.3 namespace profile. The export's 8.5
        // adapter adds its palette namespace; coverage_corpus checks that CLI.
        let expected = sandy_brown_native_xml("8.3.27.2214");
        for platform in ["8.3.27.2214", "8.5.1.1150"] {
            let native = sandy_brown_native_xml(platform);
            let body = write_native_moxel_body(&native, None).unwrap();
            let compact = body.replace(['\r', '\n'], "");
            assert!(compact.contains("{3,2,{124}}"), "{body}");
            let actual = ibcmd_moxel::extract_moxel_body_xml(
                &body,
                &Default::default(),
                &Default::default(),
                |_| None,
                |_| None,
                None,
            )
            .unwrap();
            assert_eq!(actual.as_bytes(), expected, "{platform}");
        }
    }

    #[test]
    fn sandy_brown_unknown_web_ordinal_is_refused_before_xml_publication() {
        let native = String::from_utf8(sandy_brown_native_xml("8.3.27.2214")).unwrap();
        let blue = native.replace("d3p1:SandyBrown", "d3p1:Blue");
        let body = write_native_moxel_body(blue.as_bytes(), None).unwrap();
        assert_eq!(body.matches("{10}").count(), 1);
        let unknown = body.replace("{10}", "{4294967295}");
        let error = ibcmd_moxel::extract_moxel_body_xml(
            &unknown,
            &Default::default(),
            &Default::default(),
            |_| None,
            |_| None,
            None,
        )
        .unwrap_err();
        assert_eq!(error.code(), "mxl.decoder.canonical-ir");
        let unknown_name = native.replace("d3p1:SandyBrown", "d3p1:UnknownCoverageColor");
        assert!(
            write_native_moxel_body(unknown_name.as_bytes(), None)
                .unwrap_err()
                .to_string()
                .contains("web colour UnknownCoverageColor has no stored code")
        );
    }

    /// An `Ellipse` drawing writes the tail-less record's kind 7 and the reader
    /// names it back, so an exported template recompiles.
    #[test]
    fn an_ellipse_drawing_writes_kind_seven_and_reads_back() {
        let native = String::from_utf8(sandy_brown_native_xml("8.3.27.2214")).unwrap();
        let drawing = "\t<drawing>\n\
\t\t<drawingType>Ellipse</drawingType>\n\
\t\t<id>1</id>\n\
\t\t<formatIndex>1</formatIndex>\n\
\t\t<beginRow>0</beginRow>\n\
\t\t<beginRowOffset>0</beginRowOffset>\n\
\t\t<endRow>0</endRow>\n\
\t\t<endRowOffset>100</endRowOffset>\n\
\t\t<beginColumn>0</beginColumn>\n\
\t\t<beginColumnOffset>0</beginColumnOffset>\n\
\t\t<endColumn>0</endColumn>\n\
\t\t<endColumnOffset>100</endColumnOffset>\n\
\t\t<autoSize>false</autoSize>\n\
\t\t<pictureSize>Stretch</pictureSize>\n\
\t\t<zOrder>1</zOrder>\n\
\t</drawing>\n";
        let xml = native.replace("\t<font faceName=", &format!("{drawing}\t<font faceName="));
        let body = write_native_moxel_body(xml.as_bytes(), None).expect("ellipse body");
        assert!(body.replace(['\r', '\n'], "").contains(",7,"), "{body}");
        let back = ibcmd_moxel::extract_moxel_body_xml(
            &body,
            &Default::default(),
            &Default::default(),
            |_| None,
            |_| None,
            None,
        )
        .expect("ellipse xml");
        assert!(
            back.contains("<drawingType>Ellipse</drawingType>"),
            "{back}"
        );
    }

    #[test]
    fn picture_drawing_without_image_uses_the_same_record_as_zero_index() {
        let native = String::from_utf8(sandy_brown_native_xml("8.3.27.2214")).unwrap();
        let drawing = r#"<drawing>
            <drawingType>Picture</drawingType><id>1</id><formatIndex>1</formatIndex>
            <beginRow>0</beginRow><beginRowOffset>0</beginRowOffset>
            <endRow>0</endRow><endRowOffset>100</endRowOffset>
            <beginColumn>0</beginColumn><beginColumnOffset>0</beginColumnOffset>
            <endColumn>0</endColumn><endColumnOffset>100</endColumnOffset>
            <autoSize>false</autoSize><pictureSize>Proportionally</pictureSize>
            <zOrder>1</zOrder><pictureIndex>0</pictureIndex>
        </drawing>"#;
        let explicit = native.replace("\t<font faceName=", &format!("{drawing}\t<font faceName="));
        let implicit = explicit.replace("<pictureIndex>0</pictureIndex>", "");
        let expected = write_native_moxel_body(explicit.as_bytes(), None).unwrap();
        assert_eq!(
            write_native_moxel_body(implicit.as_bytes(), None).unwrap(),
            expected
        );
        for invalid in ["-1", "1", "text"] {
            let invalid = explicit.replace(
                "<pictureIndex>0</pictureIndex>",
                &format!("<pictureIndex>{invalid}</pictureIndex>"),
            );
            assert!(write_native_moxel_body(invalid.as_bytes(), None).is_err());
        }
    }

    #[test]
    fn sandy_brown_palette_overrides_preserve_known_colours_and_refuse_unknown_ordinals() {
        let native = sandy_brown_native_xml("8.3.27.2214");
        let blue = String::from_utf8(native.clone())
            .unwrap()
            .replace("d3p1:SandyBrown", "d3p1:Blue");
        let body = write_native_moxel_body(blue.as_bytes(), None).unwrap();
        let with_override = |ordinal| {
            let mut changed = body.strip_suffix('}').unwrap().to_owned();
            changed.push_str(",{1,0,{3,2,{");
            changed.push_str(ordinal);
            changed.push_str("}}}}");
            changed
        };
        let extract = |body: &str| {
            ibcmd_moxel::extract_moxel_body_xml(
                body,
                &Default::default(),
                &Default::default(),
                |_| None,
                |_| None,
                None,
            )
        };
        assert_eq!(extract(&with_override("124")).unwrap().as_bytes(), native);
        assert!(extract(&with_override("4294967295")).is_err());
    }

    fn patch_fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("tests")
                .join("fixtures")
                .join("template-physical-preservation")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn template_patch_preserves_three_native_descriptor_companions_exactly() {
        for id in [
            "2eeea138-481c-4fde-9e8a-709d751cc469",
            "33f66222-3f4e-4535-8ce6-43eae5bed791",
            "ae1192da-f17d-4527-b9cb-4f4cce810985",
        ] {
            let base = patch_fixture(&format!("{id}.baseline.bin"));
            let old_own = patch_fixture(&format!("{id}.OWN.bin"));
            let xml = patch_fixture(&format!("{id}.xml"));
            let packed = ibcmd_metadata_blob::pack_simple_metadata_blob_from_xml_with_source(
                &base, &xml, None,
            )
            .unwrap();
            // RED: the old writer re-deflated an unchanged descriptor.
            assert_ne!(old_own, base);
            assert_eq!(
                inflate_template_patch(&packed.blob).unwrap(),
                inflate_template_patch(&base).unwrap()
            );
            assert_eq!(
                preserve_identical_template_blob(&base, &packed.blob).unwrap(),
                base
            );
            // An actual descriptor edit must keep the freshly compiled bytes.
            let changed = String::from_utf8(xml)
                .unwrap()
                .replace("<Comment/>", "<Comment>edited</Comment>");
            let packed = ibcmd_metadata_blob::pack_simple_metadata_blob_from_xml_with_source(
                &base,
                changed.as_bytes(),
                None,
            )
            .unwrap();
            assert_ne!(
                inflate_template_patch(&packed.blob).unwrap(),
                inflate_template_patch(&base).unwrap()
            );
            assert_eq!(
                preserve_identical_template_blob(&base, &packed.blob).unwrap(),
                packed.blob
            );
        }
    }

    #[test]
    fn template_patch_retains_native_spreadsheet_language_without_losing_the_body_edit() {
        let base = patch_fixture("spreadsheet.baseline.bin");
        let old_own = patch_fixture("spreadsheet.OWN.bin");
        let native = patch_fixture("spreadsheet.native.bin");
        let own_plain = inflate_template_patch(&old_own).unwrap();
        let native_plain = inflate_template_patch(&native).unwrap();
        let compiled =
            super::super::mxl::compile_evidenced_mxl(&patch_fixture("spreadsheet.xml"), None, None)
                .unwrap();
        assert_ne!(own_plain, native_plain); // actual pre-fix compiler output
        // The original partial-update regression still has its real
        // pre-fix payload; its language-preservation contract is unchanged.
        let old_result = preserve_spreadsheet_language(&base, &old_own).unwrap();
        assert_eq!(inflate_template_patch(&old_result).unwrap(), native_plain);
        // Fresh XML compilation now has the separately measured native
        // import flags before the target-aware partial preservation step.
        assert_eq!(inflate_template_patch(&compiled).unwrap(), native_plain);
        let result = preserve_spreadsheet_language(&base, &compiled).unwrap();
        assert_eq!(inflate_template_patch(&result).unwrap(), native_plain);
        assert_ne!(
            inflate_template_patch(&result).unwrap(),
            inflate_template_patch(&base).unwrap()
        );
        // Both inputs are retained native rows too: already-correct output stays raw-identical.
        assert_eq!(
            preserve_spreadsheet_language(&base, &native).unwrap(),
            native
        );
        // Historical nonzero flags are still retained when their public
        // language settings have not changed. Only the tuple is restored.
        let historical = preserve_spreadsheet_language(&old_own, &compiled).unwrap();
        assert_eq!(inflate_template_patch(&historical).unwrap(), own_plain);
    }

    #[test]
    fn template_patch_language_edit_is_not_replaced_with_the_old_setting() {
        let base = patch_fixture("spreadsheet.baseline.bin");
        let own = patch_fixture("spreadsheet.OWN.bin");
        let text = String::from_utf8(inflate_template_patch(&own).unwrap()).unwrap();
        let changed = text.replacen("{\"ru\",\"ru\",1,1,", "{\"en\",\"ru\",1,1,", 1);
        assert_ne!(changed, text);
        let changed = ibcmd_module_blob::deflate_raw(changed.as_bytes()).unwrap();
        assert_eq!(
            preserve_spreadsheet_language(&base, &changed).unwrap(),
            changed
        );
        let malformed = text.replacen("{\"ru\",\"ru\",1,1,", "{\"ru\",\"ru\",2,1,", 1);
        let malformed = ibcmd_module_blob::deflate_raw(malformed.as_bytes()).unwrap();
        assert!(preserve_spreadsheet_language(&base, &malformed).is_err());
        assert!(preserve_spreadsheet_language(&malformed, &own).is_err());
    }

    #[test]
    fn authored_spreadsheet_patch_crosses_legacy_eight_mib_limit() {
        // Repeat ordinary rows, not a single oversized cell or a fabricated
        // compressed stream. Every row is generated by the existing writer.
        let mut xml = String::from(
            r#"<document xmlns="http://v8.1c.ru/8.2/data/spreadsheet" xmlns:v8="http://v8.1c.ru/8.1/data/core"><languageSettings><currentLanguage>ru</currentLanguage><defaultLanguage>ru</defaultLanguage><languageInfo><id>ru</id><code>Russian</code><description>Russian</description></languageInfo></languageSettings><columns><size>1</size></columns>"#,
        );
        let cell = "x".repeat(2048);
        for index in 0..4500 {
            use std::fmt::Write as _;
            write!(xml, "<rowsItem><index>{index}</index><row><c><c><f>0</f><tl><v8:item><v8:lang>ru</v8:lang><v8:content>{cell}</v8:content></v8:item></tl></c></c></row></rowsItem>").unwrap();
        }
        xml.push_str("<defaultFormatIndex>1</defaultFormatIndex><format><width>72</width></format></document>");
        let packed = pack_moxel_spreadsheet_blob_from_xml(xml.as_bytes()).unwrap();
        assert!(packed.plain_bytes > 8 * 1024 * 1024);
        let plain = ibcmd_module_blob::inflate_raw(&packed.blob).unwrap();
        assert_eq!(plain.len(), packed.plain_bytes);
        let text = String::from_utf8(plain).unwrap();
        let historical = text.replacen("{\"ru\",\"ru\",0,1,", "{\"ru\",\"ru\",1,1,", 1);
        assert_ne!(historical, text);
        // A genuine changed body retains only the old language flag tuple,
        // not the old cell. A legal uncompressed DEFLATE stream also crosses
        // the separate eight-MiB compressed quota.
        let prior = historical.replacen(&cell, "Previous cell", 1);
        assert_ne!(prior, historical);
        use std::io::Write as _;
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::none());
        encoder.write_all(prior.as_bytes()).unwrap();
        let base = encoder.finish().unwrap();
        let before = hex_sha256(&base);
        assert!(base.len() > 8 * 1024 * 1024);
        assert!(preserve_spreadsheet_language(&base, &packed.blob).is_err());
        let bounded = compile_spreadsheet_template_with_policy(
            xml.as_bytes(),
            None,
            SourceOperationPolicy::Bounded,
            &mut || Ok(()),
        )
        .unwrap_err();
        assert!(matches!(
            bounded.downcast_ref::<crate::compiler::bodies::template::TemplateCodecError>(),
            Some(crate::compiler::bodies::template::TemplateCodecError::Mxl(
                _
            ))
        ));
        let compiled = compile_spreadsheet_template_with_policy(
            xml.as_bytes(),
            None,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(
            inflate_template_patch_with_policy(
                &compiled,
                SourceOperationPolicy::Source,
                &mut || Ok(())
            )
            .unwrap(),
            text.as_bytes()
        );
        // Public stage verification/export consumes the same packed row.
        // Source admission must not change the compatible reader's grammar,
        // complete-stream validation or its explicitly bounded contract.
        use ibcmd_compiler_families::compiler::bodies::mxl::{
            MxlCodecError, decode_compatible_mxl, decode_compatible_mxl_with_policy,
            decode_evidenced_mxl, decode_evidenced_mxl_with_policy,
        };
        assert!(decode_compatible_mxl(&compiled).is_err());
        assert!(decode_evidenced_mxl(&compiled).is_err());
        let strict = |bytes: &[u8]| {
            decode_evidenced_mxl_with_policy(bytes, SourceOperationPolicy::Source, &mut || Ok(()))
        };
        assert_eq!(strict(&compiled).unwrap().plaintext(), text.as_bytes());
        let decode = |bytes: &[u8]| {
            decode_compatible_mxl_with_policy(bytes, SourceOperationPolicy::Source, &mut || Ok(()))
        };
        assert_eq!(decode(&compiled).unwrap().plaintext(), text.as_bytes());
        assert!(decode(&compiled[..compiled.len() - 1]).is_err());
        assert!(strict(&compiled[..compiled.len() - 1]).is_err());
        let mut trailing = compiled.clone();
        trailing.push(0);
        assert!(decode(&trailing).is_err());
        assert!(strict(&trailing).is_err());
        let invalid_shape = text.replacen("{8,1,12,", "{8,2,12,", 1);
        assert_ne!(invalid_shape, text);
        let invalid_shape = pack_source_plain(invalid_shape.as_bytes(), &mut || Ok(())).unwrap();
        assert!(decode(&invalid_shape).is_err());
        assert!(strict(&invalid_shape).is_err());
        let mut checks = 0;
        let cancelled = decode_compatible_mxl_with_policy(
            &compiled,
            SourceOperationPolicy::Source,
            &mut || {
                checks += 1;
                if checks >= 4 {
                    Err(StorageBuildError::Interrupted("source MXL test".to_owned()))
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert_eq!(
            cancelled,
            MxlCodecError::Storage(StorageBuildError::Interrupted("source MXL test".to_owned()))
        );
        let restored = preserve_spreadsheet_language_with_policy(
            &base,
            &compiled,
            SourceOperationPolicy::Source,
            &mut || Ok(()),
        )
        .unwrap();
        assert_eq!(
            inflate_template_patch_with_policy(
                &restored,
                SourceOperationPolicy::Source,
                &mut || Ok(())
            )
            .unwrap(),
            historical.as_bytes()
        );
        assert_eq!(hex_sha256(&base), before);
        assert_eq!(
            preserve_identical_template_blob_with_policy(
                &packed.blob,
                &compiled,
                SourceOperationPolicy::Source,
                &mut || Ok(())
            )
            .unwrap(),
            packed.blob
        );
        let other = text.replacen("{\"ru\",\"ru\",0,1,", "{\"en\",\"ru\",0,1,", 1);
        let changed_settings = deflate_raw(other.as_bytes()).unwrap();
        assert_eq!(
            preserve_spreadsheet_language_with_policy(
                &base,
                &changed_settings,
                SourceOperationPolicy::Source,
                &mut || Ok(())
            )
            .unwrap(),
            changed_settings
        );
        let mut trailing = compiled.clone();
        trailing.push(0);
        for damaged in [&compiled[..compiled.len() - 1], trailing.as_slice()] {
            assert!(
                preserve_identical_template_blob_with_policy(
                    damaged,
                    damaged,
                    SourceOperationPolicy::Source,
                    &mut || Ok(())
                )
                .is_err()
            );
        }
        let mut checks = 0usize;
        let interrupted =
            inflate_template_patch_with_policy(&base, SourceOperationPolicy::Source, &mut || {
                checks += 1;
                if checks > 4 {
                    Err(StorageBuildError::Interrupted("test cancelled".into()))
                } else {
                    Ok(())
                }
            })
            .unwrap_err();
        assert!(interrupted.chain().any(|cause| matches!(cause.downcast_ref::<StorageBuildError>(), Some(StorageBuildError::Interrupted(message)) if message == "test cancelled")));
    }

    #[test]
    fn template_patch_complete_stream_and_budgets_apply_even_to_identical_rows() {
        use std::io::Write;
        let plain = inflate_template_patch(&patch_fixture("spreadsheet.native.bin")).unwrap();
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&plain).unwrap();
        encoder.flush().unwrap();
        let unfinished = encoder.get_ref().clone();
        // The complete MOXCEL plaintext has already been emitted, without StreamEnd.
        assert_eq!(ibcmd_module_blob::inflate_raw(&unfinished).unwrap(), plain);
        assert!(preserve_identical_template_blob(&unfinished, &unfinished).is_err());
        assert!(preserve_spreadsheet_language(&unfinished, &unfinished).is_err());
        let complete = encoder.finish().unwrap();
        assert_eq!(inflate_template_patch(&complete).unwrap(), plain);
        for end in 0..complete.len() {
            assert!(inflate_template_patch(&complete[..end]).is_err());
        }
        let mut trailing = complete.clone();
        trailing.push(0);
        assert!(preserve_identical_template_blob(&trailing, &trailing).is_err());
        assert!(preserve_spreadsheet_language(&complete, &trailing).is_err());
        let oversize = ibcmd_module_blob::deflate_raw(&vec![b'a'; 8 * 1024 * 1024 + 1]).unwrap();
        assert!(preserve_identical_template_blob(&oversize, &oversize).is_err());
        assert!(preserve_spreadsheet_language(&oversize, &complete).is_err());
        assert!(inflate_template_patch(&vec![0; 8 * 1024 * 1024 + 1]).is_err());
        let unknown = ibcmd_module_blob::deflate_raw(b"not a spreadsheet").unwrap();
        assert!(preserve_spreadsheet_language(&unknown, &complete).is_err());
    }
}

#[cfg(test)]
mod native_font_tests {
    use super::*;

    #[test]
    fn auto_font_rejects_qualified_members_without_losing_them() {
        let native = String::from_utf8(source("8.3.27.2214", "CovSheetAutoFontHeight")).unwrap();
        for unsupported in [
            "xmlns:x=\"urn:other\" x:height=\"9\" kind=\"AutoFont\"",
            "height=\"9\" kind=\"AutoFont\" xmlns:other=\"urn:other\" other:height=\"10\"",
            "height=\"9\" kind=\"AutoFont\" xmlnsUnsupported=\"lost\"",
        ] {
            let source = native.replace("height=\"9\" kind=\"AutoFont\"", unsupported);
            assert_ne!(source, native);
            assert!(
                write_native_moxel_body(source.as_bytes(), None).is_err(),
                "{unsupported}"
            );
        }
        let declared = native.replace(
            "kind=\"AutoFont\"",
            "kind=\"AutoFont\" xmlns:x=\"urn:unused\"",
        );
        assert!(write_native_moxel_body(declared.as_bytes(), None).is_ok());
    }

    fn source(platform: &str, name: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/1c-fixtures/coverage")
                .join(platform)
                .join("corpus-spreadsheet-facets/native/CommonTemplates")
                .join(name)
                .join("Ext/Template.xml"),
        )
        .unwrap()
    }

    fn round_trip(name: &str, record: &str) {
        let expected = source("8.3.27.2214", name);
        for platform in ["8.3.27.2214", "8.5.1.1150"] {
            let body = write_native_moxel_body(&source(platform, name), None).unwrap();
            assert!(body.replace(['\r', '\n'], "").contains(record), "{body}");
            let actual = ibcmd_moxel::extract_moxel_body_xml(
                &body,
                &Default::default(),
                &Default::default(),
                |_| None,
                |_| None,
                None,
            )
            .unwrap();
            assert_eq!(actual.as_bytes(), expected, "{platform}/{name}");
        }
    }

    #[test]
    fn auto_font_height_native_source_round_trips_completely() {
        round_trip("CovSheetAutoFontHeight", "{7,3,2,90,1,100}");
    }

    #[test]
    fn oem_fixed_font_native_source_round_trips_completely() {
        round_trip("CovSheetOEMFixedFont", "{7,1,3,{1},120,\"Arial\",1,100}");
    }

    #[test]
    fn style_font_domains_round_trip_complete_spreadsheets() {
        let canonical = String::from_utf8(source("8.3.27.2214", "CovSheetAutoFontHeight")).unwrap();
        for platform in ["8.3.27.2214", "8.5.1.1150"] {
            let native = String::from_utf8(source(platform, "CovSheetAutoFontHeight")).unwrap();
            for (name, code) in [
                ("TextFont", -20),
                ("SmallTextFont", -30),
                ("NormalTextFont", -31),
                ("LargeTextFont", -32),
                ("ExtraLargeTextFont", -33),
                ("TitleLevel2", -59),
                ("TitleLevel3", -50),
                ("TitleLevel4", -51),
                ("TitleLevel5", -52),
                ("TextLevel1", -53),
                ("TextLevel2", -54),
                ("TextLevel3", -55),
                ("SubtitleLevel1", -56),
            ] {
                let attributes = format!("ref=\"style:{name}\" kind=\"StyleItem\"");
                let input = native.replace("height=\"9\" kind=\"AutoFont\"", &attributes);
                let expected = canonical.replace("height=\"9\" kind=\"AutoFont\"", &attributes);
                assert_ne!(input, native);
                let body = write_native_moxel_body(input.as_bytes(), None).unwrap();
                assert!(
                    body.replace(['\r', '\n'], "")
                        .contains(&format!("{{7,2,0,{{{code}}},1,100}}")),
                    "{platform}/{name}: {body}"
                );
                let actual = ibcmd_moxel::extract_moxel_body_xml(
                    &body,
                    &Default::default(),
                    &Default::default(),
                    |_| None,
                    |_| None,
                    None,
                )
                .unwrap();
                assert_eq!(actual.as_bytes(), expected.as_bytes(), "{platform}/{name}");
            }
        }
    }

    #[test]
    fn style_font_domains_preserve_configuration_reference_precedence() {
        let native = String::from_utf8(source("8.3.27.2214", "CovSheetAutoFontHeight")).unwrap();
        let uuid = "12345678-1234-1234-1234-123456789abc";
        let root = std::env::temp_dir().join("moxel-font-domains-preloaded");
        for (name, reference) in [
            ("TextFont", "-20".to_owned()),
            ("TitleLevel2", format!("0,{uuid}")),
            ("TitleLevel1", format!("0,{uuid}")),
            ("SubtitleLevel2", format!("0,{uuid}")),
            ("CustomFont", format!("0,{uuid}")),
        ] {
            let xml = format!(
                "<MetaDataObject><StyleItem uuid=\"{uuid}\"><Properties><Name>{name}</Name></Properties></StyleItem></MetaDataObject>"
            );
            let context = MetadataSourceContext::with_preloaded(
                root.clone(),
                std::sync::Arc::new(HashMap::from([(
                    root.join("StyleItems").join(format!("{name}.xml")),
                    std::sync::Arc::new(xml.into_bytes()),
                )])),
            );
            let expected = native.replace(
                "height=\"9\" kind=\"AutoFont\"",
                &format!("ref=\"style:{name}\" kind=\"StyleItem\""),
            );
            let body = write_native_moxel_body(expected.as_bytes(), Some(&context)).unwrap();
            assert!(
                body.replace(['\r', '\n'], "")
                    .contains(&format!("{{7,2,0,{{{reference}}},1,100}}")),
                "{name}: {body}"
            );
            let refs =
                std::collections::BTreeMap::from([(uuid.to_owned(), format!("StyleItem.{name}"))]);
            let actual = ibcmd_moxel::extract_moxel_body_xml(
                &body,
                &refs,
                &Default::default(),
                |_| None,
                |_| None,
                None,
            )
            .unwrap();
            assert_eq!(actual.as_bytes(), expected.as_bytes(), "{name}");
        }
    }

    #[test]
    fn style_font_domains_refuse_names_without_writer_admission() {
        let native = String::from_utf8(source("8.3.27.2214", "CovSheetAutoFontHeight")).unwrap();
        for reference in [
            "style:TitleLevel1",
            "style:SubtitleLevel2",
            "style:CustomFont",
            "style:ControlBorder",
            "style:FormBackColor",
            "style:titlelevel2",
            "TitleLevel2",
            "-59",
            "+59",
        ] {
            let xml = native.replace(
                "height=\"9\" kind=\"AutoFont\"",
                &format!("ref=\"{reference}\" kind=\"StyleItem\""),
            );
            assert!(
                write_native_moxel_body(xml.as_bytes(), None).is_err(),
                "{reference}"
            );
        }
    }

    #[test]
    fn font_writer_keeps_plain_auto_font_and_rejects_unmeasured_members() {
        let native = String::from_utf8(source("8.3.27.2214", "CovSheetAutoFontHeight")).unwrap();
        let plain = native.replace("height=\"9\" kind=\"AutoFont\"", "kind=\"AutoFont\"");
        assert_ne!(plain, native);
        let body = write_native_moxel_body(plain.as_bytes(), None).unwrap();
        assert!(body.replace(['\r', '\n'], "").contains("{7,3,0,1,100}"));
        let actual = ibcmd_moxel::extract_moxel_body_xml(
            &body,
            &Default::default(),
            &Default::default(),
            |_| None,
            |_| None,
            None,
        )
        .unwrap();
        assert_eq!(actual, plain);
        for attribute in [
            "bold=\"true\"",
            "scale=\"100\"",
            "ref=\"style:TextFont\"",
            "faceName=\"Arial\"",
        ] {
            let unsupported = plain.replace(
                "kind=\"AutoFont\"",
                &format!("kind=\"AutoFont\" {attribute}"),
            );
            assert!(
                write_native_moxel_body(unsupported.as_bytes(), None).is_err(),
                "{attribute}"
            );
        }
        let oem = String::from_utf8(source("8.3.27.2214", "CovSheetOEMFixedFont")).unwrap();
        let unknown_namespace = oem.replace(SYSTEM_FONTS_NS, "https://invalid.example/fonts");
        assert_ne!(unknown_namespace, oem);
        assert!(write_native_moxel_body(unknown_namespace.as_bytes(), None).is_err());
    }
}
