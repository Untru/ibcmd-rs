//! Portable extension header codec and named descriptor adoption identities.
use super::AdoptedObject;
use crate::brace::NIL_UUID;
use anyhow::{Context, Result, anyhow, bail};
const WHITESPACE: [char; 4] = ['\r', '\n', '\t', ' '];
use ibcmd_schema::extension_adoption::{ExtensionHeaderLayout as L, HeaderSpelling};
/// The adoption state of one md header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdoptedHeader {
    /// The object's own uuid (the header's `{1,0,<uuid>}`).
    pub uuid: String,
    /// `(property guid, state)` in stored order.
    pub properties: Vec<(String, u8)>,
    /// The base object the adopted one is mapped to, when it is not the same
    /// uuid.
    pub extended_object: Option<String>,
    /// `(property guid, state, value as stored)` of the added values.
    pub added_values: Vec<(String, u8, String)>,
}

/// A descriptor row with its adoption headers normalized.
#[derive(Debug)]
pub struct NormalizedDescriptor {
    pub text: String,
    pub adopted: Vec<AdoptedHeader>,
}

/// The next `{1,0,<uuid>}` (preceded by `{3,`) or `{0,0,<uuid>}` (preceded by
/// `{1,`) at or after `from`: the index of its `{`, the spelling.
fn next_identity(text: &str, from: usize) -> Option<(usize, HeaderSpelling)> {
    let mut from = from;
    loop {
        let current = text[from..].find("{1,0,").map(|found| from + found);
        let older = text[from..].find("{0,0,").map(|found| from + found);
        let (start, spelling) = match (current, older) {
            (None, None) => return None,
            (Some(current), None) => (current, HeaderSpelling::Current),
            (None, Some(older)) => (older, HeaderSpelling::Older),
            (Some(current), Some(older)) if current <= older => (current, HeaderSpelling::Current),
            (Some(_), Some(older)) => (older, HeaderSpelling::Older),
        };
        let uuid_start = start + L::IDENTITY_PREFIX_BYTES;
        let bytes = text.as_bytes();
        let shaped = bytes.get(uuid_start + L::UUID_TEXT_BYTES) == Some(&b'}')
            && is_uuid(&text[uuid_start..uuid_start + L::UUID_TEXT_BYTES])
            && text[..start]
                .trim_end_matches(WHITESPACE)
                .ends_with(spelling.opening());
        if shaped {
            return Some((start, spelling));
        }
        from = start + L::IDENTITY_PREFIX_BYTES;
    }
}

/// Every adopted header of `text` rewritten to the ordinary tail of its
/// spelling. Text without an adopted header comes back unchanged.
pub fn normalize_descriptor(text: &str) -> Result<NormalizedDescriptor> {
    let mut adopted = Vec::new();
    let mut output = String::with_capacity(text.len());
    let mut copied = 0usize;
    let mut search = 0usize;
    while let Some((identity_start, spelling)) = next_identity(text, search) {
        search = identity_start + L::IDENTITY_PREFIX_BYTES;
        let uuid = &text[identity_start + L::IDENTITY_PREFIX_BYTES
            ..identity_start + L::IDENTITY_PREFIX_BYTES + L::UUID_TEXT_BYTES];
        let before = text[..identity_start].trim_end_matches(WHITESPACE);
        let open = before.len() - 3;
        let Some(header_end) = scan_braced_end(text, open) else {
            continue;
        };
        let Some(tail_start) = header_tail_start(text, open, header_end) else {
            continue;
        };
        if tail_start < copied {
            continue;
        }
        let tail = &text[tail_start..header_end - 1];
        let fields = split_top_level_fields(tail)?;
        if fields.first().map(|field| field.trim()) == Some("0") {
            // An ordinary header; nothing to remember.
            search = header_end.max(search);
            continue;
        }
        let header = parse_adopted_tail(uuid, &fields, spelling)?;
        output.push_str(&text[copied..tail_start]);
        output.push_str(spelling.ordinary_tail());
        copied = header_end - 1;
        adopted.push(header);
        search = search.max(header_end);
    }
    if adopted.is_empty() {
        return Ok(NormalizedDescriptor {
            text: text.to_owned(),
            adopted,
        });
    }
    output.push_str(&text[copied..]);
    Ok(NormalizedDescriptor {
        text: output,
        adopted,
    })
}

/// Decode the counted adoption tail shared by export and strict admission.
fn parse_adopted_tail(
    uuid: &str,
    fields: &[&str],
    spelling: HeaderSpelling,
) -> Result<AdoptedHeader> {
    let mut cursor = fields.iter().map(|v| v.trim());
    let mut next = || {
        cursor
            .next()
            .with_context(|| format!("adopted header {uuid} is truncated"))
    };
    if next()? != "1" {
        bail!("header {uuid} has unsupported object belonging");
    }
    let count: usize = next()?.parse().context("invalid adopted property count")?;
    if count > fields.len() / 2 {
        bail!("adopted header {uuid} property count exceeds its fields");
    }
    let mut properties = Vec::with_capacity(count);
    for _ in 0..count {
        let guid = next()?;
        let state: u8 = next()?.parse().context("invalid adopted property state")?;
        if !is_uuid(guid) || !L::adoption_property_state(guid, state) {
            bail!("adopted header {uuid} has unsupported property {guid},{state}");
        }
        properties.push((guid.to_ascii_lowercase(), state));
    }
    let extended = cursor.next();
    if spelling == HeaderSpelling::Older && extended.is_none() {
        return Ok(AdoptedHeader {
            uuid: uuid.to_ascii_lowercase(),
            properties,
            extended_object: None,
            added_values: Vec::new(),
        });
    }
    let extended = extended.context("adopted header has no extended object")?;
    if !is_uuid(extended) {
        bail!("adopted header {uuid} has an invalid extended object");
    }
    let extended_object = (extended != NIL_UUID).then(|| extended.to_ascii_lowercase());
    if spelling == HeaderSpelling::Short {
        if cursor.next().is_some() {
            bail!("short adopted header {uuid} has trailing fields");
        }
        return Ok(AdoptedHeader {
            uuid: uuid.to_ascii_lowercase(),
            properties,
            extended_object,
            added_values: Vec::new(),
        });
    }
    let added: usize = cursor
        .next()
        .context("adopted header has no added-value count")?
        .parse()
        .context("invalid added-value count")?;
    if added > fields.len() / 3 {
        bail!("adopted header {uuid} added count exceeds its fields");
    }
    let mut added_values = Vec::with_capacity(added);
    for _ in 0..added {
        let guid = cursor.next().context("missing added property")?;
        let state: u8 = cursor
            .next()
            .context("missing added state")?
            .parse()
            .context("invalid added state")?;
        let value = cursor.next().context("missing added value")?;
        if !is_uuid(guid) || !L::property_state(state) {
            bail!("adopted header {uuid} has an unsupported added property");
        }
        added_values.push((guid.to_ascii_lowercase(), state, value.to_owned()));
    }
    if cursor.next().is_some() {
        bail!("adopted header {uuid} has trailing fields");
    }
    Ok(AdoptedHeader {
        uuid: uuid.to_ascii_lowercase(),
        properties,
        extended_object,
        added_values,
    })
}

fn is_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// The index just past the `}` that closes the braced value opened at `open`.
fn scan_braced_end(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(open) != Some(&b'{') {
        return None;
    }
    let mut depth = 0usize;
    let mut index = open;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => index = skip_string(bytes, index + 1)?,
            b'{' => {
                depth += 1;
                index += 1;
            }
            b'}' => {
                depth = depth.checked_sub(1)?;
                index += 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => index += 1,
        }
    }
    None
}

/// The index just past the quote that closes a string whose body starts at
/// `from` (`""` is an escaped quote).
fn skip_string(bytes: &[u8], mut from: usize) -> Option<usize> {
    loop {
        let quote = from + bytes.get(from..)?.iter().position(|byte| *byte == b'"')?;
        if bytes.get(quote + 1) == Some(&b'"') {
            from = quote + 2;
        } else {
            return Some(quote + 1);
        }
    }
}

/// Where the tail of the md header at `open..end` starts: after the comment
/// and its comma, i.e. after the fifth top-level field.
fn header_tail_start(text: &str, open: usize, end: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = open + 1;
    for _ in 0..L::PREFIX_FIELDS {
        while index < end && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        match *bytes.get(index)? {
            b'{' => index = scan_braced_end(text, index)?,
            b'"' => index = skip_string(bytes, index + 1)?,
            _ => {
                while index < end && !matches!(bytes[index], b',' | b'}') {
                    index += 1;
                }
            }
        }
        while index < end && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if bytes.get(index) != Some(&b',') {
            return None;
        }
        index += 1;
    }
    (index < end).then_some(index)
}

/// The top-level, comma separated fields of `tail` (no surrounding braces),
/// untrimmed.
fn split_top_level_fields(tail: &str) -> Result<Vec<&str>> {
    let bytes = tail.as_bytes();
    let mut fields = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index = skip_string(bytes, index + 1)
                    .ok_or_else(|| anyhow!("unterminated string in an md header tail"))?;
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| anyhow!("unbalanced braces in an md header tail"))?
            }
            b',' if depth == 0 => {
                fields.push(&tail[start..index]);
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    fields.push(&tail[start..]);
    Ok(fields)
}

struct Header {
    uuid: String,
    name: String,
    adoption: Option<AdoptedHeader>,
}

fn headers(node: &crate::brace::Brace, out: &mut Vec<Header>) -> Result<()> {
    use crate::brace::{Brace, serialize};
    let Some(fields) = node.as_list() else {
        return Ok(());
    };
    let identity = fields.get(L::IDENTITY).and_then(Brace::as_list);
    let name = fields.get(L::NAME).and_then(Brace::as_str);
    let prefix = fields.get(L::SYNONYM).and_then(Brace::as_list).is_some()
        && fields.get(L::COMMENT).and_then(Brace::as_str).is_some();
    if prefix && let (Some(identity), Some(name)) = (identity, name) {
        let version = fields
            .get(L::VERSION)
            .and_then(Brace::as_atom)
            .unwrap_or_default();
        let identity_tag = identity
            .get(L::IDENTITY_VERSION)
            .and_then(Brace::as_atom)
            .unwrap_or_default();
        if L::header_version(version)
            || matches!(identity_tag, "0" | "1") && identity.len() == L::IDENTITY_FIELDS
        {
            let spelling = HeaderSpelling::detect(version, identity_tag)
                .context("unsupported metadata header spelling")?;
            if identity.len() != L::IDENTITY_FIELDS
                || identity.get(L::IDENTITY_RESERVED).and_then(Brace::as_atom) != Some("0")
            {
                bail!("invalid metadata header identity");
            }
            let uuid = identity
                .get(L::IDENTITY_UUID)
                .and_then(Brace::as_atom)
                .filter(|uuid| is_uuid(uuid))
                .context("invalid metadata header UUID")?
                .to_ascii_lowercase();
            if fields.get(L::SYNONYM).and_then(Brace::as_list).is_none()
                || fields.get(L::COMMENT).and_then(Brace::as_str).is_none()
            {
                bail!("invalid metadata header name/synonym/comment prefix");
            }
            let tail = fields
                .get(L::PREFIX_FIELDS..)
                .context("truncated metadata header")?
                .iter()
                .map(serialize)
                .collect::<Vec<_>>();
            let values = tail.iter().map(String::as_str).collect::<Vec<_>>();
            let adoption = if values.first() == Some(&"0") {
                if values.join(",") != spelling.ordinary_tail() {
                    bail!("ordinary metadata header {uuid} has an unclassified adoption tail");
                }
                None
            } else {
                Some(parse_adopted_tail(&uuid, &values, spelling)?)
            };
            out.push(Header {
                uuid,
                name: name.to_owned(),
                adoption,
            });
        }
    }
    for child in fields {
        headers(child, out)?;
    }
    Ok(())
}

// Configuration records have an element identity separate from the first md
// header identity. This is the existing root envelope rule, not a mismatch
// exception for an application object. Root control properties are not adopted
// owner objects in the shared structural gate.
fn configuration_row(tree: &crate::brace::Brace, name: &str) -> Result<bool> {
    use crate::brace::Brace;
    use ibcmd_schema::configuration_root::ExtensionRootVersionLayout as R;
    use ibcmd_schema::metadata_record_upgrades::ConfigurationRecordLayout;
    let fields = tree.as_list().context("descriptor root is not a list")?;
    let Some(identity) = fields.get(R::ROOT_IDENTITY).and_then(Brace::as_list) else {
        return Ok(false);
    };
    if identity.len() != R::ROOT_IDENTITY_FIELDS
        || identity.get(R::ROOT_IDENTITY_UUID).and_then(Brace::as_atom) != Some(name)
    {
        return Ok(false);
    }
    let count = fields
        .get(R::ROOT_SECTIONS)
        .and_then(Brace::as_atom)
        .and_then(|n| n.parse::<usize>().ok())
        .context("invalid Configuration section count")?;
    let tag = fields
        .get(R::ROOT_TAG)
        .and_then(Brace::as_atom)
        .unwrap_or_default();
    if !R::envelope_fields(tag, count, fields.len()) {
        bail!("invalid Configuration envelope");
    }
    let section = fields
        .get(R::ROOT_PROPERTIES_SECTION)
        .and_then(Brace::as_list)
        .context("missing Configuration properties section")?;
    if section.len() != R::SECTION_FIELDS
        || section.get(R::SECTION_CLASS).and_then(Brace::as_atom)
            != Some(ConfigurationRecordLayout::PROPERTIES_CLASS_ID)
    {
        bail!("unclassified Configuration properties section");
    }
    let payload = section
        .get(R::SECTION_PAYLOAD)
        .and_then(Brace::as_list)
        .context("invalid Configuration properties payload")?;
    if payload.get(R::PAYLOAD_TAG).and_then(Brace::as_atom) != Some("1") {
        bail!("invalid Configuration properties payload tag");
    }
    Ok(true)
}

/// Classify storage row names before selecting descriptor AST retention.
pub fn requires_descriptor_ast(name: &str) -> Result<bool> {
    if let Some((owner, suffix)) = name.split_once('.') {
        if is_uuid(owner) && !suffix.is_empty() {
            return Ok(false);
        }
        bail!("unclassified extension row {name:?}");
    }
    if !is_uuid(name) {
        if matches!(name, "root" | "version" | "versions" | "configinfo") {
            return Ok(false);
        }
        bail!("unclassified extension descriptor row {name:?}");
    }
    Ok(true)
}

/// Read a descriptor after its provider has verified complete decompression.
/// Configuration roots have a separate element/header identity and no owner
/// adoption; the manifest supplier may require that root envelope explicitly.
pub fn adopted_object_from_plain(
    name: &str,
    plain: &[u8],
    require_configuration: bool,
) -> Result<Option<AdoptedObject>> {
    if !requires_descriptor_ast(name)? {
        return Ok(None);
    }
    let tree =
        crate::brace::parse_row_strict(plain).with_context(|| format!("descriptor row {name}"))?;
    let mut found = Vec::new();
    headers(&tree, &mut found).with_context(|| format!("descriptor header {name}"))?;
    let owner = found
        .first()
        .with_context(|| format!("descriptor {name} has no classified metadata header"))?;
    let configuration = configuration_row(&tree, name)?;
    if require_configuration && !configuration {
        bail!("manifest root {name} is not a Configuration descriptor");
    }
    if !owner.uuid.eq_ignore_ascii_case(name) && !configuration {
        bail!("descriptor {name} first header belongs to {}", owner.uuid);
    }
    let mut identities = std::collections::BTreeSet::new();
    if found.iter().any(|h| !identities.insert(&h.uuid)) {
        bail!("descriptor {name} has duplicate header identities");
    }
    Ok(if !configuration {
        owner.adoption.as_ref().map(|adoption| AdoptedObject {
            row: name.to_owned(),
            uuid: owner.uuid.clone(),
            name: owner.name.clone(),
            extends: adoption.extended_object.clone(),
        })
    } else {
        None
    })
}

/// Read complete named descriptor rows. Malformed/unsupported descriptors never
/// become an empty adoption list, and strings are never searched as structure.
pub fn adopted_objects<'a>(
    rows: impl IntoIterator<Item = (&'a str, &'a [u8])>,
) -> Result<Vec<AdoptedObject>> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (name, packed) in rows {
        if !requires_descriptor_ast(name)? {
            continue;
        }
        if !seen.insert(name.to_ascii_lowercase()) {
            bail!("duplicate extension descriptor row {name}");
        }
        let plain = crate::configuration_service::inflate_complete_row(packed)
            .with_context(|| format!("descriptor {name} raw-deflate"))?;
        if let Some(object) = adopted_object_from_plain(name, &plain, false)? {
            out.push(object);
        }
    }
    Ok(out)
}

/// The quoted name that follows the identity `{1,0,<uuid>}` of a header.
#[doc(hidden)]
pub fn header_name(text: &str, uuid: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let uuid = uuid.to_ascii_lowercase();
    let at = ["{1,0,", "{0,0,"].iter().find_map(|opening| {
        let identity = format!("{opening}{uuid}}}");
        lower.find(&identity).map(|at| at + identity.len())
    })?;
    let rest = text[at..].trim_start_matches(|c| c == ',' || WHITESPACE.contains(&c));
    let rest = rest.strip_prefix('"')?;
    let mut name = String::new();
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if chars.peek() == Some(&'"') {
                chars.next();
                name.push('"');
                continue;
            }
            return Some(name);
        }
        name.push(c);
    }
    None
}

#[cfg(test)]
mod tests;
