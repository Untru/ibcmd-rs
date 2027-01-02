//! Managed-form bodies written by platform 8.5 (form layout revision `59`).
//!
//! Measured on the 8.5.1.1150 BSP 3.2.1.356 clone against the 8.3.27 BSP
//! 3.1.11.466 corpus the 8.3.27 form codec reproduces byte for byte, pairing
//! 971 forms and 38 000-odd items by form uuid and item id: platform 8.5 keeps
//! every member of every form record at the position 8.3.27 gives it and only
//! *appends* members at the end of a record, bumping the record's leading
//! revision. The root trailer gains 12 members (`50` -> `59`), an input-field
//! record 15 (`37` -> `48`), a button 7 (`31` -> `34`), a table 28 (`55` ->
//! `73`), a list addition 1 (`5` -> `6`), a form command 2 (`9` -> `11`), and
//! each property bag its own count. Colour tuples gain one trailing kind member
//! (`{3,s,{p}}` -> `{4,s,{p},s}`) and font tuples only renumber (`7` -> `8`).
//!
//! So an 8.5 body is read by *down-converting* it: every record is cut back to
//! the members 8.3.27 declares and relabelled with the 8.3.27 revision, which
//! the existing codec then reads with every slot it already knows. What the
//! appended members say is kept aside, keyed by item id, for the 2.21 writer
//! to use. The conversion is fail-closed: a record revision or property-bag
//! shape this table does not name is refused, never passed through.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow, bail};
use ibcmd_form_schema::{FormRootV85TrailerMember, FormRootV85TrailerSchema};
use ibcmd_format_schema::form::{self as form_schema, is_canonical_uuid as is_uuid};

use crate::ParsedFormBodyBlob;

/// Layout revision of a platform 8.5 managed-form root.
pub const FORM_ROOT_REVISION_8_5_1: &str = form_schema::FORM_ROOT_REVISION_8_5_1;
const FORM_ROOT_REVISION_8_3: &str = form_schema::FORM_ROOT_REVISION_8_3;
const FORM_ITEM_CLASS_UUID: &str = form_schema::FORM_ITEM_CLASS_UUID;
const FORM_COMMAND_CLASS_UUID: &str = form_schema::FORM_COMMAND_CLASS_UUID;
const FORM_CHOICE_LIST_VALUE_UUID: &str = form_schema::FORM_CHOICE_LIST_VALUE_UUID;

/// A parsed brace tuple. Leaves keep their exact text (quoted strings with
/// their quotes, base64 payloads with their own line breaks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Leaf(String),
    List(Vec<Node>),
}

impl Node {
    pub fn as_leaf(&self) -> Option<&str> {
        self.leaf()
    }

    fn leaf(&self) -> Option<&str> {
        match self {
            Self::Leaf(text) => Some(text),
            Self::List(_) => None,
        }
    }

    fn list(&self) -> Option<&[Node]> {
        match self {
            Self::Leaf(_) => None,
            Self::List(items) => Some(items),
        }
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        self.emit(&mut out);
        out
    }

    fn emit(&self, out: &mut String) {
        match self {
            Self::Leaf(text) => out.push_str(text),
            Self::List(items) => {
                out.push('{');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.emit(out);
                }
                out.push('}');
            }
        }
    }
}

/// Parses one brace tuple that starts at the first `{` of `text`.
pub fn parse_node(text: &str) -> Result<Node> {
    parse_node_with_mode(text, false)
}

/// Parses one brace tuple keeping every leaf as written except surrounding
/// whitespace — preserving trailing line breaks on `#base64:` leaves.
pub fn parse_raw_node(text: &str) -> Result<Node> {
    parse_node_with_mode(text, true)
}

fn parse_node_with_mode(text: &str, preserve_base64_trailing: bool) -> Result<Node> {
    let start = text
        .find('{')
        .ok_or_else(|| anyhow!("8.5 form body tuple has no opening brace"))?;
    let bytes = text.as_bytes();
    let (node, end) = parse_list(text, bytes, start, preserve_base64_trailing)?;
    if !text[end..].trim().is_empty() {
        bail!("8.5 form body tuple has trailing text after its closing brace");
    }
    Ok(node)
}

fn trim_leaf(text: &str, preserve_base64_trailing: bool) -> &str {
    if preserve_base64_trailing {
        let trimmed = text.trim_start();
        if trimmed.starts_with("#base64:") {
            trimmed
        } else {
            trimmed.trim_end()
        }
    } else {
        text.trim()
    }
}

fn parse_list(
    text: &str,
    bytes: &[u8],
    start: usize,
    preserve_base64_trailing: bool,
) -> Result<(Node, usize)> {
    debug_assert_eq!(bytes[start], b'{');
    let mut items = Vec::new();
    let mut index = start + 1;
    let mut leaf_start = index;
    // Whether the member being read is still a leaf (no nested list yet).
    let mut pending_leaf = true;
    while index < bytes.len() {
        match bytes[index] {
            b'"' => {
                index += 1;
                loop {
                    match bytes.get(index) {
                        Some(b'"') if bytes.get(index + 1) == Some(&b'"') => index += 2,
                        Some(b'"') => {
                            index += 1;
                            break;
                        }
                        Some(_) => index += 1,
                        None => bail!("8.5 form body has an unterminated string"),
                    }
                }
            }
            b'{' => {
                let (node, end) = parse_list(text, bytes, index, preserve_base64_trailing)?;
                items.push(node);
                pending_leaf = false;
                index = end;
                leaf_start = index;
            }
            b',' => {
                if pending_leaf {
                    items.push(Node::Leaf(
                        trim_leaf(&text[leaf_start..index], preserve_base64_trailing).to_owned(),
                    ));
                } else if !text[leaf_start..index].trim().is_empty() {
                    bail!("8.5 form body has text between a tuple and its separator");
                }
                index += 1;
                leaf_start = index;
                pending_leaf = true;
            }
            b'}' => {
                if pending_leaf {
                    let leaf = trim_leaf(&text[leaf_start..index], preserve_base64_trailing);
                    if !leaf.is_empty() || !items.is_empty() {
                        items.push(Node::Leaf(leaf.to_owned()));
                    }
                } else if !text[leaf_start..index].trim().is_empty() {
                    bail!("8.5 form body has text between a tuple and its closing brace");
                }
                return Ok((Node::List(items), index + 1));
            }
            _ => index += 1,
        }
    }
    bail!("8.5 form body has an unterminated tuple")
}

/// What the 8.5 members appended to one form item said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormItemFactsV8_5_1 {
    /// The item record's own 8.5 revision.
    pub revision: String,
    /// The members 8.5 appended to the item record, in order.
    pub tail: Vec<Node>,
    /// Every member of the 8.5 record ahead of the appended ones, and how
    /// far the optional common prefix shifts them.
    pub record: Vec<Node>,
    pub prefix_offset: usize,
    /// The item's kind code (group, field or decoration kind).
    pub kind: Option<String>,
    /// The item's property bag: its 8.5 revision, every 8.5 member, and the
    /// members 8.5 appended.
    pub bag_revision: Option<String>,
    pub bag: Vec<Node>,
    pub bag_tail: Vec<Node>,
}

/// Everything an 8.5 body carries beyond its 8.3.27 down-conversion.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormFactsV8_5_1 {
    /// The 12 members the root trailer appends.
    pub root_tail: Vec<Node>,
    /// Validated empty internal generated panels; native publishes no XML
    /// element for this storage-only state.
    pub generated_root_panels: Vec<Node>,
    /// The member 8.5 appends to every choice-list value (its picture), in
    /// document order.
    pub choice_value_pictures: Vec<Node>,
    /// The root's scale percentage (`100` unless the form sets one), the
    /// member 20 from the end of the 8.5 root record.
    pub root_scale: Option<String>,
    /// Item facts by form item id.
    pub items: BTreeMap<String, FormItemFactsV8_5_1>,
    /// Appended form-command members by command id.
    pub commands: BTreeMap<String, Vec<Node>>,
    /// Palette colour tuples left in their 8.5 shape (no 8.3.27 spelling).
    pub palette_colors: usize,
    /// Colour tuples of a kind or palette index nothing names.
    pub unknown_palette_colors: Vec<String>,
}

/// Selects a declared 8.5 body at a source-publication boundary. Unknown
/// declared shapes must not fall back to the generic compatibility reader.
pub fn is_form_body_8_5_1(body: &ParsedFormBodyBlob) -> bool {
    body.layout
        .trim_start()
        .strip_prefix('{')
        .map(|rest| rest.trim_start())
        .is_some_and(|rest| {
            rest.strip_prefix(FORM_ROOT_REVISION_8_5_1)
                .is_some_and(|after| after.trim_start().starts_with([',', '}']))
        })
}

/// The low-level fragment reader also supports legacy root-59 fragments.
/// This predicate proves a modern trailer; it is not a publication gate.
pub fn has_valid_form_body_8_5_1_trailer(body: &ParsedFormBodyBlob) -> bool {
    has_valid_form_root_8_5_1_trailer(&body.layout)
}

/// The same predicate for a raw root layout, before a legacy patch rewrites it.
pub fn has_valid_form_root_8_5_1_trailer(layout: &str) -> bool {
    root_trailer_schema(layout).is_some()
}

fn classify_root_member(fields: &[&str], index: usize) -> FormRootV85TrailerMember {
    let Some(raw) = fields.get(index).map(|field| field.trim()) else {
        return FormRootV85TrailerMember::Other;
    };
    if raw.starts_with('{') {
        ibcmd_1c_text::split_1c_braced_fields(raw, 0)
            .map_or(FormRootV85TrailerMember::Other, |record| {
                FormRootV85TrailerMember::record(&record)
            })
    } else {
        FormRootV85TrailerMember::scalar(raw)
    }
}

pub(crate) fn root_trailer_schema(layout: &str) -> Option<FormRootV85TrailerSchema> {
    let fields = ibcmd_1c_text::split_1c_braced_fields(layout, 0)?;
    FormRootV85TrailerSchema::from_raw_layout(fields.first().copied(), fields.len(), |index| {
        classify_root_member(&fields, index)
    })
}

/// Down-converts one 8.5 form body into the 8.3.27 shape the form codec reads.
pub fn down_convert_form_body_8_5_1(
    body: &ParsedFormBodyBlob,
) -> Result<(ParsedFormBodyBlob, FormFactsV8_5_1)> {
    down_convert_body(body, false)
}

pub(crate) fn initial_body(body: &ParsedFormBodyBlob) -> Result<ParsedFormBodyBlob> {
    crate::form_body::validate_modern_root_records(&body.layout)?;
    Ok(down_convert_body(body, true)?.0)
}

fn down_convert_body(
    body: &ParsedFormBodyBlob,
    initial: bool,
) -> Result<(ParsedFormBodyBlob, FormFactsV8_5_1)> {
    let (layout, mut facts) = down_convert_layout(&body.layout, initial)?;
    let mut trailing = Vec::with_capacity(body.trailing.len());
    // The base form of an adopted form is a record of its own: its items number
    // the same ids as the form's, so it is left as it is and its facts are kept
    // apart (the root's `mssql_dump::form_extension::form_adoption` converts it
    // as a body of its own).
    let base_slot = super::form_extension::adopted_base_record_slot(body);
    for (index, block) in body.trailing.iter().enumerate() {
        if Some(index) == base_slot {
            trailing.push(block.clone());
        } else if block.trim_start().starts_with('{') {
            let node = parse_node(block)?;
            let node = convert_primitives(node, &mut facts);
            let node = convert_items(node, &mut facts, None)?;
            let node = convert_values_and_commands(node, &mut facts)?;
            trailing.push(node.to_text());
        } else {
            trailing.push(block.clone());
        }
    }
    Ok((
        ParsedFormBodyBlob {
            revision: body.revision,
            layout,
            module_text: body.module_text.clone(),
            trailing,
            trailing_fields: body.trailing_fields,
        },
        facts,
    ))
}

fn down_convert_layout(raw: &str, initial: bool) -> Result<(String, FormFactsV8_5_1)> {
    let profile = root_trailer_schema(raw);
    let Some(profile) = profile else {
        bail!("8.5 form root trailer is unsupported or ambiguous");
    };
    let mut facts = FormFactsV8_5_1::default();
    // Appended services may disappear in conversion but still consume native
    // IDs. Assign on the complete raw tree before dropping those members.
    let numbering = crate::form_body::unidentified_form_item_numbering(raw);
    let layout = numbering
        .as_ref()
        .map_or(raw, |(layout, _)| layout.as_str());
    let assigned = numbering.as_ref().map(|(_, assigned)| assigned);
    let mut root = parse_node(layout)?;
    root = convert_primitives(root, &mut facts);
    root = convert_items_checked(root, &mut facts, assigned, initial)?;
    root = convert_values_and_commands(root, &mut facts)?;
    if !facts.unknown_palette_colors.is_empty() {
        bail!(
            "8.5 form body carries colour tuples no palette names: {:?}",
            facts.unknown_palette_colors
        );
    }
    let Node::List(mut root_members) = root else {
        bail!("8.5 form layout is not a tuple");
    };
    if root_members.first().and_then(Node::leaf) != Some(FORM_ROOT_REVISION_8_5_1) {
        bail!("8.5 form layout does not declare root revision 59");
    }
    root_members[0] = Node::Leaf(FORM_ROOT_REVISION_8_3.to_owned());
    let kept = profile.appended_start();
    let physical_tail = root_members.split_off(kept);
    facts.root_tail = profile
        .logical_members()
        .iter()
        .map(|index| physical_tail[*index].clone())
        .collect();
    facts.generated_root_panels = profile
        .generated_panels()
        .iter()
        .map(|index| physical_tail[*index].clone())
        .collect();
    facts.root_scale = kept
        .checked_sub(8)
        .and_then(|index| root_members.get(index))
        .and_then(Node::leaf)
        .filter(|value| is_int(value))
        .map(str::to_owned);
    // The trailer's own revision tuple sits one member before its end.
    let revision_index = profile.revision_index();
    match &mut root_members[revision_index] {
        Node::List(members)
            if members.first().and_then(Node::leaf) == Some(FORM_ROOT_REVISION_8_5_1) =>
        {
            members[0] = Node::Leaf(FORM_ROOT_REVISION_8_3.to_owned());
        }
        _ => bail!("8.5 form root trailer does not carry its `{{59,...}}` revision tuple"),
    }
    let layout = Node::List(root_members).to_text();

    Ok((layout, facts))
}

pub(crate) fn initial_layout(raw: &str) -> Result<String> {
    crate::form_body::validate_modern_root_records(raw)?;
    let (layout, _) = down_convert_layout(raw, true)?;
    Ok(layout)
}

fn is_int(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// `{4,<space>,{<payload>},<kind>}`: the 8.5 colour tuple.
fn is_color_8_5_1(members: &[Node]) -> bool {
    if members.len() != 4 || members[0].leaf() != Some("4") {
        return false;
    }
    let Some(space) = members[1].leaf() else {
        return false;
    };
    if !matches!(space, "0" | "1" | "2" | "3" | "4") {
        return false;
    }
    let Some(kind) = members[3].leaf() else {
        return false;
    };
    if !is_int(kind) {
        return false;
    }
    match members[2].list() {
        Some([Node::Leaf(value)]) => is_int(value),
        Some([Node::Leaf(zero), Node::Leaf(uuid)]) => zero == "0" && is_uuid(uuid),
        _ => false,
    }
}

/// `{8,0,<mask>,...,"<face>",1,<scale>,0}`: the 8.5 absolute font, the
/// 8.3.27 `{7,0,...}` of 19 members plus one appended `0` (all 192 absolute
/// fonts of the 8.5 BSP spreadsheets).
fn is_absolute_font_8_5_1(members: &[Node]) -> bool {
    members.len() == 20
        && members[0].leaf() == Some("8")
        && members[1].leaf() == Some("0")
        && members[2].leaf().is_some_and(is_int)
        && members[16].leaf().is_some_and(|face| face.starts_with('"'))
        && members[17].leaf() == Some("1")
        && members[18].leaf().is_some_and(is_int)
        && members[19].leaf() == Some("0")
}

/// The paired native height-only AutoFont primitive. Both projection
/// directions preserve its single member and reject other tuple profiles.
pub fn is_height_only_auto_font_tuple(members: &[Node]) -> bool {
    let [
        Node::Leaf(revision),
        Node::Leaf(kind),
        Node::Leaf(mask),
        Node::Leaf(height),
        Node::Leaf(tail),
        Node::Leaf(scale),
    ] = members
    else {
        return false;
    };
    (revision == "7" || revision == "8")
        && kind == "3"
        && mask.parse::<usize>().ok() == Some(ibcmd_moxel::MOXCEL_FONT_HEIGHT_MASK)
        && height.parse::<usize>().is_ok()
        && tail == "1"
        && scale == "100"
}

/// Both conversion directions accept the same isolated height, bold and italic records.
pub fn is_single_property_auto_font_tuple(members: &[Node]) -> bool {
    if is_height_only_auto_font_tuple(members) {
        return true;
    }
    let [
        Node::Leaf(rev),
        Node::Leaf(kind),
        Node::Leaf(mask),
        Node::Leaf(value),
        Node::Leaf(tail),
        Node::Leaf(scale),
    ] = members
    else {
        return false;
    };
    ibcmd_form_schema::FormFontMaskLayout::is_auto_style([rev, kind, mask, value, tail, scale])
}

/// `{8,<kind>,<mask>,...,1,<scale>}`: the 8.5 font tuple, the 8.3.27 `{7,...}`
/// member for member.
fn is_font_8_5_1(members: &[Node]) -> bool {
    if members.len() < 5 || members[0].leaf() != Some("8") {
        return false;
    }
    let (Some(kind), Some(mask)) = (members[1].leaf(), members[2].leaf()) else {
        return false;
    };
    if !is_int(mask) || members[members.len() - 2].leaf() != Some("1") {
        return false;
    }
    if !members[members.len() - 1].leaf().is_some_and(is_int) {
        return false;
    }
    match kind {
        ibcmd_form_schema::FormFontMaskLayout::AUTO_KIND => {
            (members.len() == 5 && mask == ibcmd_form_schema::FormFontMaskLayout::EMPTY_MASK)
                || is_single_property_auto_font_tuple(members)
        }
        "1" | "2" => members[3].list().is_some(),
        _ => false,
    }
}

/// The 2.21 spelling of a palette colour index.
///
/// 8.5.1.1150 BSP native tree: every item carrying exactly one palette tuple
/// and one `pal:` element pairs index and name without exception over the 78
/// such items. An index the table does not name refuses the body.
pub fn palette_color_name_8_5_1(index: i64) -> Option<String> {
    // The shared 8.5 table (`ibcmd_1c_vocab::palette`): `7` is `Blue` and
    // `15` is `Gray` -- an enum value colour
    // (`Enums/УдалитьСостоянияИнтеграцииОбъектов`) sits beside the same
    // record's `pal:Red` (2) and `pal:Green` (5).
    u8::try_from(index)
        .ok()
        .and_then(ibcmd_1c_vocab::spellings::palette)
}

/// The 2.21 spelling of a palette colour tuple, if `text` is one.
pub fn palette_color_8_5_1(text: &str) -> Option<String> {
    palette_color_index_8_5_1(text.trim()).and_then(palette_color_name_8_5_1)
}

/// Palette colour: space `4` ("automatic" to an 8.3.27 reader) with kind `5`.
pub fn palette_color_index_8_5_1(text: &str) -> Option<i64> {
    let node = parse_node(text).ok()?;
    let members = node.list()?;
    if !is_color_8_5_1(members) || members[1].leaf() != Some("4") || members[3].leaf() != Some("5")
    {
        return None;
    }
    match members[2].list()? {
        [Node::Leaf(value)] => value.parse().ok(),
        _ => None,
    }
}

/// The span of the brace tuple that opens at `start`, if it closes within
/// `limit` bytes.
pub fn short_tuple_end(bytes: &[u8], start: usize, limit: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut index = start;
    let end = bytes.len().min(start.saturating_add(limit));
    while index < end {
        match bytes[index] {
            b'"' => {
                index += 1;
                while index < end {
                    if bytes[index] == b'"' {
                        if bytes.get(index + 1) == Some(&b'"') {
                            index += 2;
                            continue;
                        }
                        break;
                    }
                    index += 1;
                }
            }
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// Rewrites, in place, every 8.5 colour and font tuple of a stored text into
/// its 8.3.27 spelling, leaving every other byte as stored.
///
/// Both shapes are 8.5's own: neither a `{4,<space>,{<payload>},<kind>}`
/// colour nor an `{8,<kind>,<mask>,...,1,<scale>}` font occurs anywhere in the
/// 60 000-odd 8.3.27 rows of the BSP and ERP УХ corpora (metadata texts and
/// 25 030 form bodies, `F:/ibcmd/lab/v85/tools/shapescan.py`), while the 8.5
/// BSP rows carry them by the tens of thousands. Rewriting them therefore
/// changes nothing an 8.3.27 base stores. A palette colour, which 8.3.27
/// cannot spell, stays as stored for the readers that name palettes.
pub fn rewrite_primitives_8_5_1_in_place(text: &str) -> std::borrow::Cow<'_, str> {
    const MAX_TUPLE: usize = 512;
    let bytes = text.as_bytes();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut index = 0;
    let mut in_string = false;
    while index + 3 <= bytes.len() {
        if in_string {
            if bytes[index] == b'"' {
                if bytes.get(index + 1) == Some(&b'"') {
                    index += 2;
                    continue;
                }
                in_string = false;
            }
            index += 1;
            continue;
        }
        if bytes[index] == b'"' {
            in_string = true;
            index += 1;
            continue;
        }
        let lead = &bytes[index..index + 3];
        if lead != b"{4," && lead != b"{8," {
            index += 1;
            continue;
        }
        let Some(end) = short_tuple_end(bytes, index, MAX_TUPLE) else {
            index += 1;
            continue;
        };
        let Ok(node) = parse_node(&text[index..end]) else {
            index += 1;
            continue;
        };
        let members = node.list().unwrap_or_default();
        if is_color_8_5_1(members) && members[1].leaf() == members[3].leaf() {
            let mut replacement = String::from("{3,");
            replacement.push_str(members[1].leaf().unwrap_or_default());
            replacement.push(',');
            replacement.push_str(&members[2].to_text());
            replacement.push('}');
            edits.push((index, end, replacement));
            index = end;
            continue;
        }
        if is_font_8_5_1(members) {
            edits.push((index + 1, index + 2, "7".to_owned()));
            index = end;
            continue;
        }
        if is_absolute_font_8_5_1(members) {
            let mut converted = members.to_vec();
            converted.truncate(19);
            converted[0] = Node::Leaf("7".to_owned());
            edits.push((index, end, Node::List(converted).to_text()));
            index = end;
            continue;
        }
        index += 1;
    }
    if edits.is_empty() {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end, replacement) in edits {
        out.push_str(&text[cursor..start]);
        out.push_str(&replacement);
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    std::borrow::Cow::Owned(out)
}

/// Rewrites the 8.5 colour and font tuples of any brace text into their
/// 8.3.27 spelling. A palette colour, which 8.3.27 cannot spell, is refused.
pub fn down_convert_primitives_8_5_1_text(text: &str) -> Result<String> {
    let mut facts = FormFactsV8_5_1::default();
    let node = convert_primitives(parse_node(text)?, &mut facts);
    if facts.palette_colors != 0 {
        bail!(
            "8.5 tuple carries {} palette colour(s)",
            facts.palette_colors
        );
    }
    Ok(node.to_text())
}

fn convert_primitives(node: Node, facts: &mut FormFactsV8_5_1) -> Node {
    let Node::List(members) = node else {
        return node;
    };
    let members: Vec<Node> = members
        .into_iter()
        .map(|member| convert_primitives(member, facts))
        .collect();
    if is_color_8_5_1(&members) {
        if members[1].leaf() == members[3].leaf() {
            let mut members = members;
            members.truncate(3);
            members[0] = Node::Leaf("3".to_owned());
            return Node::List(members);
        }
        facts.palette_colors += 1;
        let index = match members[2].list() {
            Some([Node::Leaf(value)]) => value.parse::<i64>().ok(),
            _ => None,
        };
        if members[1].leaf() != Some("4")
            || members[3].leaf() != Some("5")
            || index.and_then(palette_color_name_8_5_1).is_none()
        {
            facts
                .unknown_palette_colors
                .push(Node::List(members.clone()).to_text());
        }
        return Node::List(members);
    }
    if is_font_8_5_1(&members) {
        let mut members = members;
        members[0] = Node::Leaf("7".to_owned());
        return Node::List(members);
    }
    if is_absolute_font_8_5_1(&members) {
        let mut members = members;
        members.truncate(19);
        members[0] = Node::Leaf("7".to_owned());
        return Node::List(members);
    }
    Node::List(members)
}

/// A form item record: `{<revision>,{<id>,<form item class>},...}`.
fn item_identity(members: &[Node]) -> Option<&str> {
    if members.len() < 20 || !members[0].leaf().is_some_and(is_int) {
        return None;
    }
    match members[1].list()? {
        [Node::Leaf(id), Node::Leaf(class)] if class == FORM_ITEM_CLASS_UUID && is_int(id) => {
            Some(id)
        }
        _ => None,
    }
}

/// 8.5 item revision -> (8.3.27 revision, appended members).
pub fn item_revision(revision: &str) -> Option<(&'static str, usize)> {
    form_schema::item_revision_from_8_5_1(revision)
        .map(|spec| (spec.v8_3_rev, spec.v8_5_1_tail_len))
}

/// The property-bag slot of a record that carries one, before the optional
/// common prefix shifts it.
pub fn bag_base_slot(v8_3_revision: &str) -> Option<usize> {
    form_schema::bag_base_slot(v8_3_revision)
}

/// (owner 8.3.27 revision, item kind, 8.5 bag revision, 8.5 bag length) ->
/// (8.3.27 bag revision, appended members).
pub fn bag_revision(
    v8_3_owner: &str,
    kind: &str,
    revision: &str,
    len: usize,
) -> Option<(&'static str, usize)> {
    form_schema::down_bag_revision(v8_3_owner, kind, revision, len)
}

// Native XML omits these default panels and the 8.5 writer regenerates them.
fn default_action_panel_slots(owner: &[Node]) -> impl Iterator<Item = usize> + '_ {
    use ibcmd_schema::FormGeneratedActionPanel as Panel;
    let owner_revision = item_identity(owner)
        .and_then(|_| owner[0].leaf())
        .unwrap_or_default();
    Panel::slots(
        owner_revision,
        owner.len(),
        matches!(owner.get(5), Some(Node::List(_))),
    )
    .filter_map(|(slot, name_slot, layout)| {
        let panel = owner.get(slot)?.list()?;
        item_identity(panel)?;
        if panel[0].leaf() != Some(Panel::RECORD_REVISION) {
            return None;
        }
        let owner_name = owner.get(name_slot)?.leaf()?;
        let expected = parse_node(&layout.default_payload(owner_name)?).ok()?;
        (expected.list()? == panel.get(Panel::PAYLOAD_SLOT..)?).then_some(slot)
    })
}

// A PDF field can store both services. Native 8.5 publishes the table
// alone. Prove that the suppressed view and its services are defaults.
fn default_pdf_view(view: &Node, owner: &str, facts: &FormFactsV8_5_1) -> Option<bool> {
    use ibcmd_form_native as native;
    use ibcmd_form_schema::{FormFieldSchema, FormSearchStringAdditionSchema as Addition};
    fn identity(node: &Node) -> Option<(&str, String)> {
        let fields = node.list()?;
        let name = fields.get(FormFieldSchema::SERVICE_NAME)?.leaf()?;
        Some((
            item_identity(fields)?,
            name.strip_prefix('"')?
                .strip_suffix('"')?
                .replace("\"\"", "\""),
        ))
    }
    let (id, name) = identity(view)?;
    let [tail] = facts.items.get(id)?.tail.as_slice() else {
        return None;
    };
    if tail.leaf()? != Addition::EMPTY_MODERN_TAIL {
        return None;
    }
    let fields = view.list()?;
    let (menu, menu_name) = identity(fields.get(Addition::MENU_SLOT)?)?;
    let (tip, tip_name) = identity(fields.get(Addition::TIP_SLOT)?)?;
    let expected = native::format_table_addition(&native::NativeTableAddition {
        id,
        name: &name,
        user_visible: None,
        kind: 1,
        visible: true,
        enabled: true,
        title: "{1,0}",
        tooltip_title: "{1,0}",
        tooltip_representation: None,
        payload: &native::format_view_status_addition_payload(None, true, None)?,
        context_menu: &native::format_field_context_menu(menu, &menu_name, None, &[]),
        extended_tooltip: &native::format_extended_tooltip(tip, &tip_name, "0"),
        source_item: owner,
        source_kind: 1,
        children: "0",
        group_horizontal_align: None,
        display_importance: None,
    })?;
    Some(view.to_text() == expected)
}

fn convert_items(
    node: Node,
    facts: &mut FormFactsV8_5_1,
    assigned: Option<&BTreeSet<String>>,
) -> Result<Node> {
    convert_items_checked(node, facts, assigned, false)
}

fn convert_items_checked(
    node: Node,
    facts: &mut FormFactsV8_5_1,
    assigned: Option<&BTreeSet<String>>,
    initial: bool,
) -> Result<Node> {
    let Node::List(members) = node else {
        return Ok(node);
    };
    let generated_panels = {
        let mut panels = default_action_panel_slots(&members);
        [panels.next(), panels.next()]
    };
    let mut members = members
        .into_iter()
        .enumerate()
        .map(|(slot, member)| {
            if generated_panels.contains(&Some(slot)) {
                Ok(member)
            } else {
                convert_items_checked(member, facts, assigned, initial)
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let Some(id) = item_identity(&members).map(ToOwned::to_owned) else {
        return Ok(Node::List(members));
    };
    // These records were anonymous in the input. Numbering must not make
    // the converter admit a previously unmeasured property-bag profile.
    if assigned.is_some_and(|assigned| assigned.contains(&id)) {
        return Ok(Node::List(members));
    }
    let revision = members[0].leaf().unwrap_or_default().to_owned();
    let (v8_3, appended) = item_revision(&revision)
        .ok_or_else(|| anyhow!("8.5 form item {id} declares unknown record revision {revision}"))?;
    let kept = members
        .len()
        .checked_sub(appended)
        .filter(|&len| len > 1)
        .ok_or_else(|| {
            anyhow!("8.5 form item {id} revision {revision} has no complete header before its tail")
        })?;
    let tail = members.split_off(kept);
    if initial
        && !form_schema::button_importance_is_known(&revision, tail.len(), |slot| {
            tail.get(slot).and_then(Node::as_leaf)
        })
    {
        bail!("8.5 form Button id {id} has unknown ButtonImportance");
    }
    members[0] = Node::Leaf(v8_3.to_owned());
    let mut item_facts = FormItemFactsV8_5_1 {
        revision,
        tail,
        ..FormItemFactsV8_5_1::default()
    };
    // The optional common prefix is a tuple ahead of the kind code and shifts
    // every later member, the bag with them.
    let has_prefix = matches!(members.get(5), Some(Node::List(_)));
    if item_facts.revision == ibcmd_form_schema::FormFieldSchema::MODERN_RECORD {
        use ibcmd_form_schema::FormFieldSchema as Field;
        let offset = usize::from(has_prefix);
        let count = Field::PDF_VIEW_COUNT + offset;
        if members.get(Field::KIND + offset).and_then(Node::leaf) == Some("20")
            && let Some([views, view, tables, table]) = members.get(count..)
            && views.leaf() == Some("1")
            && tables.leaf() == Some("1")
            && table.list().and_then(|v| v.first()).and_then(Node::leaf) == Some("55")
        {
            if default_pdf_view(view, &id, facts) != Some(true) {
                bail!(
                    "8.5 PDFDocumentField {id} has a non-default ViewStatusAddition beside Table"
                );
            }
            members.remove(count + 1);
            members[count] = Node::Leaf("0".to_owned());
        }
    }
    let kept = members.len();
    item_facts.prefix_offset =
        form_schema::modern_item_prefix(&item_facts.revision, kept, has_prefix).ok_or_else(
            || {
                anyhow!(
                    "8.5 form item {id} revision {} has unsupported prefix length {kept}",
                    item_facts.revision
                )
            },
        )?;
    item_facts.record = members.clone();
    if let Some(base) = bag_base_slot(v8_3) {
        let offset = item_facts.prefix_offset;
        let kind = members
            .get(5 + offset)
            .and_then(Node::leaf)
            .ok_or_else(|| anyhow!("8.5 form item {id} carries no kind code"))?
            .to_owned();
        let slot = base + offset;
        let Some(Node::List(bag)) = members.get_mut(slot) else {
            bail!("8.5 form item {id} (kind {kind}) carries no property bag at member {slot}");
        };
        let bag_lead = bag
            .first()
            .and_then(Node::leaf)
            .filter(|lead| is_int(lead))
            .ok_or_else(|| anyhow!("8.5 form item {id} property bag has no revision"))?
            .to_owned();
        let (bag_v8_3, bag_appended) = bag_revision(v8_3, &kind, &bag_lead, bag.len())
            .ok_or_else(|| {
                anyhow!(
                    "8.5 form item {id} (revision {}, kind {kind}) carries unknown property bag {{{bag_lead},...}} with {} members",
                    item_facts.revision,
                    bag.len()
                )
            })?;
        item_facts.bag = bag.clone();
        let bag_kept = bag.len() - bag_appended;
        item_facts.bag_tail = bag.split_off(bag_kept);
        item_facts.bag_revision = Some(bag_lead);
        bag[0] = Node::Leaf(bag_v8_3.to_owned());
        if v8_3 == ibcmd_form_schema::FormFieldSchema::RECORD
            && kind == ibcmd_form_schema::FormFieldSchema::REPRESENTABLE_KIND
        {
            use ibcmd_form_schema::FormFieldSchema as Field;
            if bag
                .get(Field::DOCUMENT_EVENTS)
                .map(Node::to_text)
                .as_deref()
                != Some("{0,1,0}")
            {
                bail!("unmeasured RepresentableDocumentField.Events");
            }
            members[Field::KIND + offset] = Node::Leaf(Field::DOCUMENT_KIND.to_owned());
        }
        item_facts.kind = Some(kind);
    }
    facts.items.insert(id, item_facts);
    Ok(Node::List(members))
}

/// Form commands append two members to the 8.3.27 record, after all action
/// bindings. Native 8.5.1.1529 ERP УХ commands with two actions have 23 members.
fn convert_values_and_commands(node: Node, facts: &mut FormFactsV8_5_1) -> Result<Node> {
    let Node::List(members) = node else {
        return Ok(node);
    };
    let mut members = members
        .into_iter()
        .map(|member| convert_values_and_commands(member, facts))
        .collect::<Result<Vec<_>>>()?;
    let command_id = match members.get(1).and_then(Node::list) {
        Some([Node::Leaf(id), Node::Leaf(class)])
            if class == FORM_COMMAND_CLASS_UUID && is_int(id) && members.len() > 4 =>
        {
            Some(id.clone())
        }
        _ => None,
    };
    if let Some(id) = command_id {
        let lead = members[0].leaf();
        let len = members.len();
        let body_len = members
            .get(ibcmd_form_schema::FormCommandSchema::ACTION_BINDING_COUNT_SLOT)
            .and_then(Node::leaf)
            .and_then(|bindings| bindings.parse().ok())
            .and_then(ibcmd_form_schema::FormCommandSchema::member_count_8_3_27)
            .filter(|count| count.checked_add(2) == Some(len));
        let Some(body_len) = body_len.filter(|_| lead == Some("11")) else {
            bail!("8.5 form command {id} declares unknown revision {lead:?} with {len} members");
        };
        let tail = members.split_off(body_len);
        members[0] = Node::Leaf("9".to_owned());
        facts.commands.insert(id, tail);
        return Ok(Node::List(members));
    }
    // A choice-list value: `{"#",<value class>,{1,...}}` with seven members,
    // the 8.3.27 `{0,...}` with six plus one appended.
    if members.len() == 3
        && members[0].leaf() == Some("\"#\"")
        && members[1].leaf() == Some(FORM_CHOICE_LIST_VALUE_UUID)
        && let Node::List(value) = &mut members[2]
    {
        match (value.first().and_then(Node::leaf), value.len()) {
            (Some("1"), 7) => {
                let picture = value.pop().expect("seven members");
                facts.choice_value_pictures.push(picture);
                value[0] = Node::Leaf("0".to_owned());
            }
            (lead, len) => bail!(
                "8.5 form choice-list value declares unknown revision {lead:?} with {len} members"
            ),
        }
    }
    Ok(Node::List(members))
}

/// The events 8.5 lets a usual group handle, by the identifier its event
/// record stores (8.5.1.1150 BSP: three `Click` handlers).
pub fn group_event_name_8_5_1(id: &str) -> Option<&'static str> {
    ibcmd_format_schema::form_events::group_event_name_8_5_1(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_font_height_projection_preserves_quoted_and_escaped_application_text() {
        let input =
            r#"{0,"{8,3,2,90,1,100}","before ""{8,3,2,95,1,100}"" after",{8,3,2,90,1,100}}"#;
        let expected =
            r#"{0,"{8,3,2,90,1,100}","before ""{8,3,2,95,1,100}"" after",{7,3,2,90,1,100}}"#;
        assert_eq!(rewrite_primitives_8_5_1_in_place(input), expected);
        assert_eq!(down_convert_primitives_8_5_1_text(input).unwrap(), expected);
    }

    #[test]
    fn auto_font_height_rewrites_without_changing_other_bytes() {
        assert_eq!(
            rewrite_primitives_8_5_1_in_place("{0,\r\n{8,3,2,90,1,100},\"keep\"}"),
            "{0,\r\n{7,3,2,90,1,100},\"keep\"}"
        );
    }

    #[test]
    fn auto_font_height_down_converts_as_a_tree() {
        assert_eq!(
            down_convert_primitives_8_5_1_text("{0,{8,3,2,90,1,100},\"keep\"}").unwrap(),
            "{0,{7,3,2,90,1,100},\"keep\"}"
        );
    }

    #[test]
    fn auto_font_profile_controls_preserve_unknown_tuples() {
        for (input, expected) in [
            ("{8,3,0,1,100}", "{7,3,0,1,100}"),
            ("{8,3,4,700,1,100}", "{7,3,4,700,1,100}"),
            ("{8,3,8,1,1,100}", "{7,3,8,1,1,100}"),
            ("{8,3,8,0,1,100}", "{8,3,8,0,1,100}"),
            ("{8,3,4,700,1,110}", "{8,3,4,700,1,110}"),
            (
                "{8,1,3,{1},120,\"Arial\",1,100}",
                "{7,1,3,{1},120,\"Arial\",1,100}",
            ),
            ("{7,3,2,90,1,100}", "{7,3,2,90,1,100}"),
            ("{8,3,0,90,1,100}", "{8,3,0,90,1,100}"),
            ("{8,3,4,90,1,100}", "{8,3,4,90,1,100}"),
            ("{8,3,514,90,1,100}", "{8,3,514,90,1,100}"),
            ("{8,3,2,90,91,1,100}", "{8,3,2,90,91,1,100}"),
            ("{8,3,2,\"90\",1,100}", "{8,3,2,\"90\",1,100}"),
            ("{8,3,2,90,0,100}", "{8,3,2,90,0,100}"),
            ("{8,3,2,90,1,101}", "{8,3,2,90,1,101}"),
        ] {
            assert_eq!(
                rewrite_primitives_8_5_1_in_place(input),
                expected,
                "{input}"
            );
            assert_eq!(
                down_convert_primitives_8_5_1_text(input).unwrap(),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn table_suffix_cannot_consume_the_form_item_header() {
        let (_, appended) = item_revision("73").unwrap();
        let mut members = vec![Node::Leaf("0".into()); appended];
        members[0] = Node::Leaf("73".into());
        members[1] = Node::List(vec![
            Node::Leaf("17".into()),
            Node::Leaf(FORM_ITEM_CLASS_UUID.into()),
        ]);
        let error =
            convert_items(Node::List(members), &mut FormFactsV8_5_1::default(), None).unwrap_err();
        let message = error.to_string();
        for part in ["form item 17", "revision 73", "header"] {
            assert!(message.contains(part), "{message}");
        }
    }

    #[test]
    fn numbering_keeps_anonymous_conversion_admission_without_relaxing_explicit_items() {
        let anonymous = format!(
            r#"{{22,{{0}},0,0,0,10,"Deferred",{}}}"#,
            std::iter::repeat_n("0", 13).collect::<Vec<_>>().join(",")
        );
        let (numbered, assigned) =
            crate::form_body::unidentified_form_item_numbering(&anonymous).unwrap();
        let expected = parse_node(&numbered).unwrap();
        let mut facts = FormFactsV8_5_1::default();
        assert_eq!(
            convert_items(expected.clone(), &mut facts, Some(&assigned)).unwrap(),
            expected
        );
        assert!(facts.items.is_empty());
        // The same explicit record still fails its unmeasured bag profile.
        assert!(convert_items(expected, &mut FormFactsV8_5_1::default(), None).is_err());
    }

    #[test]
    fn native_default_selected_rows_action_panel_keeps_slots_and_rejects_a_changed_bag() {
        let raw = concat!(
            "{22,{66,02023637-7868-4a5f-8576-835a76e0c9ba},1,0,0,10,",
            r#""TestПанельДействийВыделенныхСтрок","#,
            "{1,0},{1,0},0,1,0,0,0,2,2,{4,4,{0},4},{8,3,0,1,100},{0,0,0},1,",
            "{0,1,0,1},0,1,0,0,0,3,3,0}"
        );
        let mut facts = FormFactsV8_5_1::default();
        let panel = convert_primitives(parse_node(raw).unwrap(), &mut facts);
        let mut owner = vec![Node::Leaf("0".to_owned()); 74];
        owner[0] = Node::Leaf("48".to_owned());
        owner[1] = parse_node("{4,02023637-7868-4a5f-8576-835a76e0c9ba}").unwrap();
        owner[6] = Node::Leaf(r#""Test""#.to_owned());
        owner[5] = Node::Leaf("10".to_owned());
        owner[39] = Node::List(
            std::iter::once(Node::Leaf("2".to_owned()))
                .chain(std::iter::repeat_n(Node::Leaf("0".to_owned()), 17))
                .collect(),
        );
        owner[63] = panel.clone();
        assert!(default_action_panel_slots(&owner).any(|slot| slot == 63));
        let converted = convert_items(Node::List(owner.clone()), &mut facts, None).unwrap();
        assert_eq!(converted.list().unwrap().len(), 59);
        assert_eq!(facts.items["4"].tail[4], panel);
        owner[62] = panel.clone();
        assert!(!default_action_panel_slots(&owner).any(|slot| slot == 62));
        owner[6] = Node::Leaf(r#""Other""#.to_owned());
        assert!(!default_action_panel_slots(&owner).any(|slot| slot == 63));
        assert!(convert_items(panel, &mut facts, None).is_err());

        owner[6] = Node::Leaf(r#""Test""#.to_owned());
        let changed = raw.replace("{0,1,0,1}", "{0,1,0,0}");
        owner[63] = convert_primitives(parse_node(&changed).unwrap(), &mut facts);
        assert!(!default_action_panel_slots(&owner).any(|slot| slot == 63));
    }

    #[test]
    fn round_trips_a_tuple_with_strings_and_base64() {
        let text = "{4,\r\n{59,0,\"a,\"\"b}\"},{#base64:QUJD\r\nREVG},{},{1,}}";
        let node = parse_node(text).unwrap();
        assert_eq!(
            node.to_text(),
            "{4,{59,0,\"a,\"\"b}\"},{#base64:QUJD\r\nREVG},{},{1,}}"
        );
    }

    fn generated_panel(id: i32) -> String {
        let mut fields = vec!["0".to_owned(); 29];
        for (slot, value) in [
            (0, "22"),
            (2, "1"),
            (5, "9"),
            (6, "\"Generated\""),
            (7, "{1,0}"),
            (8, "{1,0}"),
            (10, "1"),
            (14, "2"),
            (15, "2"),
            (16, "{4,4,{0},4}"),
            (17, "{8,3,0,1,100}"),
            (18, "{0,0,0}"),
            (19, "1"),
            (20, "{1,0,1,0}"),
            (22, "1"),
            (26, "3"),
            (27, "3"),
        ] {
            fields[slot] = value.to_owned();
        }
        fields[1] = format!("{{{id},02023637-7868-4a5f-8576-835a76e0c9ba}}");
        format!("{{{}}}", fields.join(","))
    }

    fn optional_panel_body(mask: u8) -> ParsedFormBodyBlob {
        let mut fields = vec!["59".to_owned()];
        fields.extend(vec!["0".to_owned(); 12]);
        fields.extend(["{59,0}".to_owned(), "1".to_owned()]);
        for slot in 0..12 {
            if let Some(role) = [2, 3, 9].iter().position(|candidate| *candidate == slot) {
                if mask & (1 << role) != 0 {
                    fields.push("1".to_owned());
                    fields.push(generated_panel(-2 - role as i32));
                } else {
                    fields.push("0".to_owned());
                }
            } else {
                fields.push("0".to_owned());
            }
        }
        ParsedFormBodyBlob {
            revision: crate::FormBodyRevision::V4,
            layout: format!("{{{}}}", fields.join(",")),
            module_text: String::new(),
            trailing: Vec::new(),
            trailing_fields: 0,
        }
    }

    #[test]
    fn legacy_revision_59_fragment_requires_explicit_compatibility_reader() {
        let mut body = optional_panel_body(0);
        body.layout =
            "{59,{22,{-1,02023637-7868-4a5f-8576-835a76e0c9ba},0,0,0,9,\"Bar\",{1,0}}}".to_owned();
        assert!(is_form_body_8_5_1(&body));
        assert!(!has_valid_form_body_8_5_1_trailer(&body));
        assert!(down_convert_form_body_8_5_1(&body).is_err());
    }

    #[test]
    fn optional_root_panels_do_not_hide_the_85_profile() {
        for mask in 0..8 {
            let body = optional_panel_body(mask);
            assert!(is_form_body_8_5_1(&body), "mask={mask}");
            let (converted, facts) = down_convert_form_body_8_5_1(&body).unwrap();
            let mut expected = vec!["50".to_owned()];
            expected.extend(vec!["0".to_owned(); 12]);
            expected.extend(["{50,0}".to_owned(), "1".to_owned()]);
            assert_eq!(
                converted.layout,
                format!("{{{}}}", expected.join(",")),
                "mask={mask}"
            );
            let logical = (0..12)
                .map(|slot| {
                    Node::Leaf(
                        if [2, 3, 9]
                            .iter()
                            .position(|candidate| *candidate == slot)
                            .is_some_and(|role| mask & (1 << role) != 0)
                        {
                            "1"
                        } else {
                            "0"
                        }
                        .to_owned(),
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(facts.root_tail, logical, "mask={mask}");
            assert_eq!(
                facts.generated_root_panels.len(),
                mask.count_ones() as usize
            );
        }
    }

    #[test]
    fn child_items_title_location_slot_survives_all_optional_root_panel_masks() {
        for mask in 0..8 {
            for code in ["0", "1", "2", "3"] {
                let mut fields = vec!["59".to_owned()];
                fields.extend(vec!["0".to_owned(); 12]);
                fields.extend(["{59,0}".to_owned(), "1".to_owned()]);
                for slot in 0..12 {
                    if let Some(role) = [2, 3, 9].iter().position(|candidate| *candidate == slot) {
                        if mask & (1 << role) != 0 {
                            fields.push("1".to_owned());
                            fields.push(generated_panel(-2 - role as i32));
                        } else {
                            fields.push("0".to_owned());
                        }
                    } else if slot
                        == ibcmd_form_schema::FormRootChildItemsTitleLocationSchema::tail_slot()
                    {
                        fields.push(code.to_owned());
                    } else {
                        fields.push("0".to_owned());
                    }
                }
                let body = ParsedFormBodyBlob {
                    revision: crate::FormBodyRevision::V4,
                    layout: format!("{{{}}}", fields.join(",")),
                    module_text: String::new(),
                    trailing: Vec::new(),
                    trailing_fields: 0,
                };
                let (_, facts) = down_convert_form_body_8_5_1(&body).unwrap();
                assert_eq!(
                    facts.root_tail.len(),
                    FormRootV85TrailerSchema::LOGICAL_MEMBERS,
                    "mask={mask} code={code}"
                );
                assert_eq!(
                    facts.root_tail
                        [ibcmd_form_schema::FormRootChildItemsTitleLocationSchema::tail_slot()],
                    Node::Leaf(code.to_owned()),
                    "mask={mask} code={code}"
                );
            }
        }
    }

    #[test]
    fn invalid_optional_panel_flag_refuses_the_declared_85_profile() {
        let mut body = optional_panel_body(0);
        let Node::List(mut fields) = parse_node(&body.layout).unwrap() else {
            panic!()
        };
        fields[17] = Node::Leaf("2".to_owned());
        body.layout = Node::List(fields).to_text();
        assert!(is_form_body_8_5_1(&body));
        assert!(down_convert_form_body_8_5_1(&body).is_err());
    }

    #[test]
    fn malformed_optional_panel_payloads_and_extra_members_refuse() {
        for defect in 0..7 {
            let mut body = optional_panel_body(1);
            let Node::List(mut fields) = parse_node(&body.layout).unwrap() else {
                panic!()
            };
            match defect {
                0 => fields[18] = Node::Leaf("0".to_owned()),
                1 => fields[18] = parse_node(&generated_panel(-3)).unwrap(),
                2 => {
                    let Node::List(panel) = &mut fields[18] else {
                        panic!()
                    };
                    panel[1] = parse_node("{-2,00000000-0000-0000-0000-000000000000}").unwrap();
                }
                3 => {
                    let Node::List(panel) = &mut fields[18] else {
                        panic!()
                    };
                    panel[20] = parse_node("{1,1,1,0}").unwrap();
                }
                4 => fields[13] = parse_node("{50,0}").unwrap(),
                5 => fields.push(Node::Leaf("0".to_owned())),
                6 => {
                    let Node::List(panel) = &mut fields[18] else {
                        panic!()
                    };
                    panel[6] = Node::Leaf("\"one\"junk\"two\"".to_owned());
                }
                _ => unreachable!(),
            }
            body.layout = Node::List(fields).to_text();
            assert!(is_form_body_8_5_1(&body));
            assert!(
                down_convert_form_body_8_5_1(&body).is_err(),
                "defect={defect}"
            );
        }
        let mut legacy = optional_panel_body(0);
        legacy.layout = legacy.layout.replacen("{59,", "{50,", 1);
        assert!(!is_form_body_8_5_1(&legacy));
    }
    #[test]
    fn a_tables_common_prefix_shifts_the_generated_panel_owner_name() {
        let mut owner = vec![Node::Leaf("0".to_owned()); 80];
        owner[0] = Node::Leaf("73".to_owned());
        owner[1] = parse_node("{4,02023637-7868-4a5f-8576-835a76e0c9ba}").unwrap();
        owner[5] = parse_node(r#"{0,{0,{"B",1},0}}"#).unwrap();
        owner[6] = Node::Leaf(r#""Rows""#.to_owned());
        let panel = concat!(
            "{22,{66,02023637-7868-4a5f-8576-835a76e0c9ba},1,0,0,10,",
            r#""RowsПанельДействийВыделенныхСтрок","#,
            "{1,0},{1,0},0,1,0,0,0,2,2,{4,4,{0},4},{8,3,0,1,100},{0,0,0},1,",
            "{0,1,0,1},0,1,0,0,0,3,3,0}"
        );
        owner[60] = convert_primitives(parse_node(panel).unwrap(), &mut FormFactsV8_5_1::default());
        assert_eq!(default_action_panel_slots(&owner).collect::<Vec<_>>(), [60]);
    }
}
