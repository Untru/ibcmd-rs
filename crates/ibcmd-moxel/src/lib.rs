//! Decoder of the native MOXCEL spreadsheet body and its XML writer.
//!
//! A spreadsheet template (`Template.xml` of a `SpreadsheetDocument` layout)
//! is stored as a compressed compatible-MXL container whose body is a 1C
//! braced value. This crate reads that body into a canonical spreadsheet IR
//! (`mxl_ir`) and writes the XML the platform publishes for it, byte for
//! byte.
//!
//! The root crate reaches it through `mssql_dump`: the container codec
//! (`compiler::bodies::mxl::decode_compatible_mxl`) and the 8.5 primitive
//! rewrite (`mssql_dump::form::layout_8_5_1`) stay in the root, whose thin
//! entry points hand this crate the decoded body text. The root also passes
//! its built-in platform type and picture tables as lookup functions. The
//! crate depends on nothing in the
//! root, so a root rebuild reuses it.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

use ibcmd_1c_text::{
    PALETTE_COLORS_NS, extract_base64_payload, parse_non_zero_uuid, parse_uuid_field, xml_bool,
};
use serde::Serialize;

mod chart_v85;
mod mxl_ir;
mod root_helpers;

pub use chart_v85::up_convert_chart_records_8_5_1;
pub use mxl_ir::{MxlDiagnostic, MxlDiagnosticStage};
use mxl_ir::{MxlFormatReferenceMap, MxlPaletteProvenance, MxlSpreadsheetWritePlan};
use root_helpers::{STD_PICTURE_INFORMATION_UUID, STD_PICTURE_SAVE_FILE_UUID};

/// The root's table of built-in platform type identifiers
/// (`mssql_dump::builtin_type_reference`): the XML type name of a platform
/// type identifier, `None` for an identifier the table does not know.
pub type BuiltinTypeReference = fn(&str) -> Option<&'static str>;

/// `ibcmd_1c_text::escape_xml_element_text` written straight into the output: the same
/// bytes (`\r\n` read as `\n`, then `&`, `<` and `>` escaped) without
/// building the escaped copy first.
struct XmlElementText<'a>(&'a str);

impl std::fmt::Display for XmlElementText<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for_each_element_text_piece(self.0, |piece| formatter.write_str(piece))
    }
}

/// Hands `value` to `write` in the pieces that spell it as element text.
fn for_each_element_text_piece<E>(
    value: &str,
    mut write: impl FnMut(&str) -> Result<(), E>,
) -> Result<(), E> {
    let bytes = value.as_bytes();
    let mut start = 0usize;
    let mut index = 0usize;
    while index < bytes.len() {
        let (replacement, width) = match bytes[index] {
            b'&' => ("&amp;", 1),
            b'<' => ("&lt;", 1),
            b'>' => ("&gt;", 1),
            b'\r' if bytes.get(index + 1) == Some(&b'\n') => ("\n", 2),
            _ => {
                index += 1;
                continue;
            }
        };
        write(&value[start..index])?;
        write(replacement)?;
        index += width;
        start = index;
    }
    write(&value[start..])
}

/// Appends `value` in decimal: what `{}` writes for it.
fn push_decimal(xml: &mut String, value: usize) {
    let mut digits = [0u8; 20];
    let mut at = digits.len();
    let mut rest = value;
    loop {
        at -= 1;
        digits[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    xml.push_str(std::str::from_utf8(&digits[at..]).expect("decimal digits are ASCII"));
}

/// Appends `value` as [`XmlElementText`] writes it.
fn push_xml_element_text(xml: &mut String, value: &str) {
    let _ = for_each_element_text_piece(value, |piece| {
        xml.push_str(piece);
        Ok::<(), std::convert::Infallible>(())
    });
}

/// Appends `<tag>value</tag>` and a line break after `indent`, the value
/// escaped as element text.
fn push_xml_text_element(xml: &mut String, indent: &str, tag: &str, value: &str) {
    xml.push_str(indent);
    xml.push('<');
    xml.push_str(tag);
    xml.push('>');
    push_xml_element_text(xml, value);
    xml.push_str("</");
    xml.push_str(tag);
    xml.push_str(">\r\n");
}

/// `ibcmd_1c_text::escape_xml_text` written straight into the output.
struct XmlText<'a>(&'a str);

impl std::fmt::Display for XmlText<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = self.0;
        let mut start = 0usize;
        for (index, byte) in value.bytes().enumerate() {
            let replacement = match byte {
                b'&' => "&amp;",
                b'<' => "&lt;",
                b'>' => "&gt;",
                b'"' => "&quot;",
                _ => continue,
            };
            formatter.write_str(&value[start..index])?;
            formatter.write_str(replacement)?;
            start = index + 1;
        }
        formatter.write_str(&value[start..])
    }
}

// ---------------------------------------------------------------------------
// The body's brace splitter.
//
// The decoder splits millions of short records and reads some long ones --
// the format table -- in several passes. This splitter shadows the shared
// `split_1c_braced_fields` for this module: it walks the bytes once, returns
// the fields inline, and, while a conversion holds a [`SplitCacheScope`] on
// its body, remembers the split of every long slice of that body, so a long
// value is scanned once per conversion. A slice of any other text (a string
// built along the way) is never cached: only the body is known to outlive the
// scope unchanged.

/// Slices shorter than this are split again rather than remembered: their
/// scan is cheaper than the cache's bookkeeping, and short values -- a cell,
/// its text -- are read once anyway.
const SPLIT_CACHE_MIN_LEN: usize = 4096;

#[derive(Default)]
struct SplitKeyHasher(u64);

impl std::hash::Hasher for SplitKeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64(u64::from(*byte));
        }
    }
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

type SplitOffsets = std::rc::Rc<[(u32, u32)]>;

struct SplitCache {
    base: usize,
    end: usize,
    /// (slice address, slice length, start) -> the split's field offsets
    /// relative to the slice, `None` when the slice does not split.
    splits: HashMap<
        (usize, usize, usize),
        Option<SplitOffsets>,
        std::hash::BuildHasherDefault<SplitKeyHasher>,
    >,
}

thread_local! {
    static SPLIT_CACHE: std::cell::RefCell<Option<SplitCache>> =
        const { std::cell::RefCell::new(None) };
}

/// Remembers the splits of `body`'s slices until dropped.
struct SplitCacheScope {
    previous: Option<SplitCache>,
}

impl SplitCacheScope {
    fn new(body: &str) -> Self {
        let base = body.as_ptr() as usize;
        let cache = SplitCache {
            base,
            end: base + body.len(),
            splits: HashMap::default(),
        };
        let previous = SPLIT_CACHE.with(|slot| slot.borrow_mut().replace(cache));
        Self { previous }
    }
}

impl Drop for SplitCacheScope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        SPLIT_CACHE.with(|slot| *slot.borrow_mut() = previous);
    }
}

/// How many fields a [`BracedFields`] keeps without a heap allocation: every
/// cell record, localized item, colour and group record fits.
const INLINE_BRACED_FIELDS: usize = 16;

/// The fields of one braced value, read as a slice. The decoder splits
/// millions of short records and throws each split away at once, so the usual
/// record keeps its fields inline and only a longer one moves to the heap.
#[derive(Clone, Debug)]
pub struct BracedFields<'a> {
    inline: [&'a str; INLINE_BRACED_FIELDS],
    len: usize,
    spilled: Vec<&'a str>,
}

impl<'a> BracedFields<'a> {
    fn new() -> Self {
        Self {
            inline: [""; INLINE_BRACED_FIELDS],
            len: 0,
            spilled: Vec::new(),
        }
    }

    fn push(&mut self, field: &'a str) {
        if self.spilled.is_empty() {
            if self.len < INLINE_BRACED_FIELDS {
                self.inline[self.len] = field;
                self.len += 1;
                return;
            }
            self.spilled.reserve(INLINE_BRACED_FIELDS * 2);
            self.spilled.extend_from_slice(&self.inline);
        }
        self.spilled.push(field);
    }
}

impl<'a> std::ops::Deref for BracedFields<'a> {
    type Target = [&'a str];

    fn deref(&self) -> &[&'a str] {
        if self.spilled.is_empty() {
            &self.inline[..self.len]
        } else {
            &self.spilled
        }
    }
}

impl<'a> IntoIterator for BracedFields<'a> {
    type Item = &'a str;
    type IntoIter = std::iter::Chain<
        std::iter::Take<std::array::IntoIter<&'a str, INLINE_BRACED_FIELDS>>,
        std::vec::IntoIter<&'a str>,
    >;

    fn into_iter(self) -> Self::IntoIter {
        let inline = if self.spilled.is_empty() { self.len } else { 0 };
        self.inline.into_iter().take(inline).chain(self.spilled)
    }
}

impl<'a, 'b> IntoIterator for &'b BracedFields<'a> {
    type Item = &'b &'a str;
    type IntoIter = std::slice::Iter<'b, &'a str>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// `ibcmd_1c_text::parse_1c_string`: content without a doubled quote is copied
/// as it stands.
fn parse_1c_string(text: &str) -> Option<String> {
    let text = text.trim();
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    Some(if inner.contains('"') {
        inner.replace("\"\"", "\"")
    } else {
        inner.to_owned()
    })
}

/// The first byte of field `n` of the braced value `text`, past ASCII
/// whitespace; `None` when the value holds no such field.
fn braced_field_first_byte(text: &str, n: usize) -> Option<u8> {
    if !text.starts_with('{') {
        return None;
    }
    // Field 0 opens right behind the brace, every other one behind the comma
    // that ends the field in front of it.
    let mut start = Some(1usize);
    if n > 0 {
        start = None;
        let mut ended = 0usize;
        walk_braced_fields(text, 0, |_, end, last| {
            ended += 1;
            if ended == n && !last {
                start = Some(end + 1);
                return std::ops::ControlFlow::Break(());
            }
            std::ops::ControlFlow::Continue(())
        });
    }
    text.as_bytes()[start?..]
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
}

/// The top-level fields of the braced value at `start`, trimmed: the same
/// answer as `ibcmd_1c_text::split_1c_braced_fields`.
#[doc(hidden)]
pub fn split_1c_braced_fields(text: &str, start: usize) -> Option<BracedFields<'_>> {
    if text.len() < SPLIT_CACHE_MIN_LEN {
        return split_braced_inline(text, start);
    }
    let address = text.as_ptr() as usize;
    let key = (address, text.len(), start);
    let cached = SPLIT_CACHE.with(|slot| {
        let slot = slot.borrow();
        let cache = slot.as_ref()?;
        if address < cache.base || address + text.len() > cache.end {
            return None;
        }
        Some(cache.splits.get(&key).cloned())
    });
    match cached {
        // Not a slice of the body in scope.
        None => split_braced_inline(text, start),
        Some(Some(Some(offsets))) => {
            let mut fields = BracedFields::new();
            for &(from, to) in offsets.iter() {
                fields.push(&text[from as usize..to as usize]);
            }
            Some(fields)
        }
        Some(Some(None)) => None,
        Some(None) => {
            let fields = split_braced_inline(text, start);
            let offsets = fields.as_ref().map(|fields| {
                fields
                    .iter()
                    .map(|field| {
                        let from = field.as_ptr() as usize - address;
                        (from as u32, (from + field.len()) as u32)
                    })
                    .collect::<SplitOffsets>()
            });
            SPLIT_CACHE.with(|slot| {
                if let Some(cache) = slot.borrow_mut().as_mut() {
                    cache.splits.insert(key, offsets);
                }
            });
            fields
        }
    }
}

/// How a walk over a braced value ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BracedWalk {
    /// The value closed.
    Closed,
    /// The visitor stopped the walk.
    Stopped,
    /// The value does not open where the walk started, or never closes.
    Unclosed,
}

/// Walks the braced value that opens with `{` at `start` in one pass over the
/// bytes -- the delimiters are all ASCII. Fields part at depth-one commas
/// outside strings (`""` escapes a quote), and nothing inside a string but its
/// closing quote is looked at. `field` receives each top-level field's byte
/// range, untrimmed, as the field ends, and whether it is the last one; a
/// `Break` stops the walk.
fn walk_braced_fields(
    text: &str,
    start: usize,
    mut field: impl FnMut(usize, usize, bool) -> std::ops::ControlFlow<()>,
) -> BracedWalk {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'{') {
        return BracedWalk::Unclosed;
    }
    let mut depth = 1usize;
    let mut in_string = false;
    let mut field_start = start + 1;
    let mut index = start + 1;
    while index < bytes.len() {
        if in_string {
            let Some(offset) = text[index..].find('"') else {
                return BracedWalk::Unclosed;
            };
            index += offset;
            if bytes.get(index + 1) == Some(&b'"') {
                index += 2;
                continue;
            }
            in_string = false;
            index += 1;
            continue;
        }
        match bytes[index] {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return if field(field_start, index, true).is_break() {
                        BracedWalk::Stopped
                    } else {
                        BracedWalk::Closed
                    };
                }
            }
            b',' if depth == 1 => {
                if field(field_start, index, false).is_break() {
                    return BracedWalk::Stopped;
                }
                field_start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    BracedWalk::Unclosed
}

/// [`split_braced_bytes`] into a [`BracedFields`].
fn split_braced_inline(text: &str, start: usize) -> Option<BracedFields<'_>> {
    let mut fields = BracedFields::new();
    let walk = walk_braced_fields(text, start, |from, to, _| {
        fields.push(text[from..to].trim());
        std::ops::ControlFlow::Continue(())
    });
    (walk == BracedWalk::Closed).then_some(fields)
}

/// The trimmed top-level fields of the braced value at `start`, the shared
/// splitter's answer; `None` when the value does not open there or never
/// closes.
fn split_braced_bytes(text: &str, start: usize) -> Option<Vec<&str>> {
    let mut fields = Vec::new();
    let walk = walk_braced_fields(text, start, |from, to, _| {
        fields.push(text[from..to].trim());
        std::ops::ControlFlow::Continue(())
    });
    (walk == BracedWalk::Closed).then_some(fields)
}

/// The root fields with the byte offsets of their values in `body`, as
/// `ibcmd_1c_text`'s `split_1c_braced_fields_with_spans` spells them.
fn moxel_root_field_spans<'a>(body: &str, fields: &[&'a str]) -> Vec<(&'a str, usize, usize)> {
    let base = body.as_ptr() as usize;
    fields
        .iter()
        .map(|field| {
            let from = field.as_ptr() as usize - base;
            (*field, from, from + field.len())
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The root fields' shapes.
//
// Most passes of the decoder walk every root field and try to read it as the
// record they look for, and the root of a large template holds millions of
// fields -- nearly all of them cell records that only the row reader wants.
// Each root field's shape is read once per conversion: how many fields its
// braced value splits into and the integer it leads with. A pass looks at the
// shape first and reads only the fields whose shape its record can have.
// Every skip restates a check the record's own reader makes before anything
// else, so each pass finds exactly what it found before.

/// `split_1c_braced_fields(field, 0)` yields nothing.
const NOT_BRACED: u32 = u32::MAX;
/// The leading value is not a canonical integer.
const OTHER_HEAD: i32 = i32::MIN;

/// A root field as the passes see it.
#[derive(Clone, Copy, Debug)]
struct RootFieldShape {
    /// How many fields the field's split yields, or [`NOT_BRACED`].
    len: u32,
    /// The split's leading field -- the field itself when it does not split --
    /// as a canonical integer: `0`, or at most nine digits with no leading
    /// zero after an optional `-`. [`OTHER_HEAD`] for anything else, which a
    /// reader that parses the value has to read to know.
    head: i32,
}

/// The canonical integer `text` spells, or [`OTHER_HEAD`]. A canonical
/// spelling is the only one of its value, so comparing values compares the
/// text, and `parse` reads exactly this value from it.
fn canonical_i32(text: &str) -> i32 {
    let bytes = text.as_bytes();
    let (negative, digits) = match bytes.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, bytes),
    };
    if digits.is_empty()
        || digits.len() > 9
        || !digits.iter().all(u8::is_ascii_digit)
        || (digits[0] == b'0' && (digits.len() > 1 || negative))
    {
        return OTHER_HEAD;
    }
    let value = digits
        .iter()
        .fold(0i32, |value, digit| value * 10 + i32::from(digit - b'0'));
    if negative { -value } else { value }
}

impl RootFieldShape {
    /// The shape of `split_1c_braced_fields(field, 0)`, read the same way.
    fn of(field: &str) -> Self {
        if !field.starts_with('{') {
            return Self {
                len: NOT_BRACED,
                head: canonical_i32(field),
            };
        }
        let mut len = 0u32;
        let mut head = OTHER_HEAD;
        let walk = walk_braced_fields(field, 0, |from, to, _| {
            if len == 0 {
                head = canonical_i32(field[from..to].trim());
            }
            len += 1;
            std::ops::ControlFlow::Continue(())
        });
        if walk == BracedWalk::Closed {
            Self { len, head }
        } else {
            Self {
                len: NOT_BRACED,
                head: OTHER_HEAD,
            }
        }
    }

    fn braced(self) -> bool {
        self.len != NOT_BRACED
    }

    /// A braced value whose leading field is exactly `value`.
    fn leads_with(self, value: i32) -> bool {
        self.braced() && self.head == value
    }

    /// What `parse::<usize>()` makes of the value the head was read from:
    /// `Err` when it fails, `Ok(None)` when only reading the text can tell.
    fn head_usize(self) -> Result<Option<usize>, ()> {
        match self.head {
            OTHER_HEAD => Ok(None),
            head if head < 0 => Err(()),
            head => Ok(Some(head as usize)),
        }
    }

    /// What `field.trim().parse::<usize>()` makes of the root field itself: a
    /// braced field opens with `{` and never parses.
    fn scalar_usize(self) -> Result<Option<usize>, ()> {
        if self.braced() {
            return Err(());
        }
        self.head_usize()
    }

    /// Whether this can be a braced value that leads with a count in
    /// `min..=max` and holds exactly `count * per + extra` fields.
    fn may_be_counted(self, min: usize, max: usize, per: usize, extra: usize) -> bool {
        if !self.braced() {
            return false;
        }
        match self.head_usize() {
            Err(()) => false,
            Ok(None) => true,
            Ok(Some(count)) => {
                count >= min
                    && count <= max
                    && count
                        .checked_mul(per)
                        .and_then(|fields| fields.checked_add(extra))
                        == Some(self.len as usize)
            }
        }
    }

    /// Whether this can be a format record: `parse_moxel_format` splits it
    /// and reads its leading field as a `u64` member mask.
    fn may_be_format(self) -> bool {
        self.braced() && self.head_usize().is_ok()
    }
}

/// The shapes of the root fields a conversion is decoding.
struct RootShapes {
    /// Address and length of the root field slice the shapes describe.
    fields: usize,
    len: usize,
    shapes: Vec<RootFieldShape>,
    /// The palette span, once located.
    palette: std::cell::OnceCell<Result<Option<(usize, usize)>, ()>>,
}

thread_local! {
    static ROOT_SHAPES: std::cell::RefCell<Option<std::rc::Rc<RootShapes>>> =
        const { std::cell::RefCell::new(None) };
}

/// Keeps the shapes of `fields` available to the passes until dropped.
struct RootShapesScope {
    previous: Option<std::rc::Rc<RootShapes>>,
}

impl RootShapesScope {
    fn new(fields: &[&str]) -> Self {
        let shapes = std::rc::Rc::new(RootShapes {
            fields: fields.as_ptr() as usize,
            len: fields.len(),
            shapes: fields
                .iter()
                .map(|field| RootFieldShape::of(field))
                .collect(),
            palette: std::cell::OnceCell::new(),
        });
        let previous = ROOT_SHAPES.with(|slot| slot.borrow_mut().replace(shapes));
        Self { previous }
    }
}

impl Drop for RootShapesScope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        ROOT_SHAPES.with(|slot| *slot.borrow_mut() = previous);
    }
}

/// The shapes of `fields`, when `fields` are the root fields being decoded.
fn root_shapes(fields: &[&str]) -> Option<std::rc::Rc<RootShapes>> {
    ROOT_SHAPES.with(|slot| {
        slot.borrow()
            .as_ref()
            .filter(|shapes| {
                shapes.fields == fields.as_ptr() as usize && shapes.len == fields.len()
            })
            .cloned()
    })
}

/// Whether the field at `index` can pass `test`: always, where no shapes are
/// known.
fn root_shape_allows(
    shapes: Option<&RootShapes>,
    index: usize,
    test: impl Fn(RootFieldShape) -> bool,
) -> bool {
    shapes.is_none_or(|shapes| shapes.shapes.get(index).is_some_and(|shape| test(*shape)))
}

/// A decoded spreadsheet plus the exact palette/reference plan that the XML
/// projection is allowed to consume.  Keeping this private makes the current
/// slice additive: legacy parser helpers can remain available while production
/// extraction crosses the explicit boundary below.
struct DecodedMoxelSpreadsheet {
    spreadsheet: MoxelSpreadsheet,
    write_plan: MxlSpreadsheetWritePlan,
}

pub struct MoxelSpreadsheet {
    pub column_count: usize,
    /// The document's own language record, the fourth top-level field.
    ///
    /// Evidence (native 1С:УТ 11.5.27.75): all 674 distinct bodies behind the
    /// 683 standalone spreadsheet templates carry
    /// `{"ru","ru",0,1,"ru","Русский","Русский",0}` and publish exactly that
    /// block, so reading the field changes nothing there; the 22 spreadsheet
    /// blocks embedded in forms carry three forms, and the platform publishes
    /// a different thing for each. `None` is a record this reader cannot
    /// spell, which keeps the block it has always written.
    pub language_settings: Option<MoxelLanguageSettings>,
    /// The template-mode flag, the fourteenth top-level field. Two embedded
    /// bodies are byte-equal but for this scalar and the platform's outputs
    /// differ by exactly the presence of `<templateMode>`; every standalone
    /// body stores 1.
    pub template_mode: bool,
    /// The step direction the fifteenth top-level field states, when it states
    /// one this reader can name.
    ///
    /// The scalar sits between the template-mode flag and the row count, and
    /// the row block behind it has the same layout whatever it says. `2` is
    /// what 17 048 of the stand's 17 050 spreadsheet templates carry and none
    /// of them publishes a `<stepDirection>`; `3` is carried by exactly two --
    /// ERP УХ 3.2.12.6's `DataProcessors/
    /// ДокументооборотСКонтролирующимиОрганами/Templates/ПечатьСертификат`
    /// and `…/ПечатьСертификатПриказФСБ50` -- and those two are also the only
    /// files in any of the eight stand corpora that publish one, as
    /// `<stepDirection>WithoutMove</stepDirection>`.
    pub step_direction: Option<&'static str>,
    pub column_sets: Vec<MoxelColumnSet>,
    pub column_formats: Vec<MoxelFormat>,
    pub extra_formats: BTreeMap<usize, MoxelFormat>,
    pub default_format_width: Option<usize>,
    /// Font slot carried by the same leading record the default width came
    /// from, published with that width when the default format is materialized.
    pub default_format_font: Option<usize>,
    pub default_format: MoxelFormat,
    pub formats: Vec<MoxelFormat>,
    /// The document's format table in the order the body stores it, before the
    /// column/pool split reorders it.
    ///
    /// A header/footer record names a position in *this* table, not in the
    /// published pool, so the published reference can only be recovered from
    /// the record's own bytes. Empty when the body carries no format table the
    /// reader can spell, which leaves the reference on its previous path.
    pub source_formats: Vec<MoxelFormat>,
    pub rows: Vec<MoxelRow>,
    pub vertical_groups: Vec<MoxelVerticalGroup>,
    pub horizontal_groups: Vec<MoxelVerticalGroup>,
    pub merges: Vec<MoxelMerge>,
    pub horizontal_unmerges: Vec<MoxelMerge>,
    pub vertical_unmerges: Vec<MoxelMerge>,
    pub page_breaks: MoxelPageBreaks,
    pub named_items: Vec<MoxelNamedItem>,
    #[allow(dead_code)]
    pub areas: Vec<MoxelArea>,
    /// The source position each internal format slot came from, in internal
    /// order. The column/pool split is position-only, so this is that same
    /// split run over `1..=n`; empty when there is no table to split.
    pub internal_sources: Vec<usize>,
    /// The published format pool as internal slots, in the order the platform
    /// itself writes it: every stored reference in publication order, each
    /// source-table entry taking the next position the first time it is named.
    /// `None` where the document does not present a source table this order can
    /// be built from, which leaves the pool on its previous path.
    pub first_use_pool: Option<Vec<usize>>,
    pub print_area: Option<MoxelArea>,
    /// The repeating band `<repeatRows>` names, read from the first four of
    /// the ten scalars behind the print-area record.
    pub repeat_rows: Option<MoxelArea>,
    /// `groupsBackColor`, `groupsColor`, `headersBackColor`, `headersColor`, in
    /// publication order, each `None` where the document leaves the role at its
    /// default.
    pub group_header_colors: [Option<String>; 4],
    pub print_settings: Option<MoxelPrintSettings>,
    pub lines: Vec<MoxelLine>,
    pub fonts: Vec<MoxelFont>,
    /// Source font slots omitted because their style UUID could not be resolved.
    /// None means the decoder recognized no font records. Some(0) means
    /// it decoded a run with every style resolved.
    pub unresolved_font_styles: Option<usize>,
    pub drawings: Vec<MoxelDrawing>,
    pub pictures: Vec<MoxelPicture>,
    pub header_footer_format_index: Option<usize>,
    /// The six header/footer slots in publication order, present only when the
    /// document publishes at least one of them.
    pub header_footer_slots: Option<Vec<Option<MoxelHeaderFooter>>>,
    pub default_format_index: Option<usize>,
    /// The document's leading default-format record, the fifth top-level field
    /// of the MOXCEL body, decoded as a format.
    pub leading_default_format: Option<MoxelFormat>,
    pub source_format_map: Option<MoxelSourceFormatMap>,
    pub height: usize,
    /// Document-level tables the format members at bits 23, 25 and 34 index
    /// into.
    pub value_types: Vec<MoxelValueType>,
    pub control_types: Vec<String>,
    pub mask_refs: Vec<Vec<MoxelLocalizedValue>>,
    /// Base spreadsheet document embedded by an extension template (`<baseSheet>`).
    pub base_sheet: Option<Box<MoxelSpreadsheet>>,
    /// Extension merge mode paired with `base_sheet` (`<extensionMethod>`).
    pub extension_method: Option<MoxelExtensionMethod>,
}

/// Extension template merge method (`<extensionMethod>`), stored right behind
/// the optional `<baseSheet>` body in the MOXCEL tail (`0` = Replace, `1` = Merge).
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum MoxelExtensionMethod {
    Merge,
    Replace,
}

impl MoxelExtensionMethod {
    pub const fn as_xml_str(self) -> &'static str {
        match self {
            Self::Merge => "Merge",
            Self::Replace => "Replace",
        }
    }
}

/// A decoded language record.
pub enum MoxelLanguageSettings {
    /// The `#` placeholder: `{"#","",0,1,"#","Язык по умолчанию",…}`, which the
    /// platform answers with no `<languageSettings>` element at all.
    Placeholder,
    /// A named record: the current and default language, then the descriptors.
    Named {
        current: String,
        default: String,
        infos: Vec<MoxelLanguageInfo>,
    },
}

pub struct MoxelLanguageInfo {
    pub id: String,
    pub code: String,
    pub description: String,
}

/// `{current, default, 0, count, (id, code, description) * count, 0}`.
pub fn parse_moxel_language_settings(text: &str) -> Option<MoxelLanguageSettings> {
    let fields = split_1c_braced_fields(text, 0)?;
    let current = parse_1c_string(fields.first()?)?;
    let default = parse_1c_string(fields.get(1)?)?;
    let count = fields.get(3)?.trim().parse::<usize>().ok()?;
    // The older root revision `8` stores the record without its closing `0`
    // (see `compiler::bodies::mxl::decode_plain`, which admits it only there).
    if count > 64 || (fields.len() != count * 3 + 5 && fields.len() != count * 3 + 4) {
        return None;
    }
    if current == "#" {
        return Some(MoxelLanguageSettings::Placeholder);
    }
    let mut infos = Vec::with_capacity(count);
    for descriptor in fields[4..4 + count * 3].chunks_exact(3) {
        infos.push(MoxelLanguageInfo {
            id: parse_1c_string(descriptor.first()?)?,
            code: parse_1c_string(descriptor.get(1)?)?,
            description: parse_1c_string(descriptor.get(2)?)?,
        });
    }
    Some(MoxelLanguageSettings::Named {
        current,
        default,
        infos,
    })
}

pub struct MoxelSourceFormatMap {
    source_to_internal: Vec<usize>,
    internal_to_source: Vec<usize>,
    output_source_order: Vec<usize>,
}

impl MoxelSourceFormatMap {
    pub fn try_new(
        format_count: usize,
        internal_column_sources: &[usize],
        output_column_sources: &[usize],
    ) -> Option<Self> {
        // A non-identity per-set order is the typed admission for this path.
        if format_count == 0
            || internal_column_sources.is_empty()
            || output_column_sources.is_empty()
            || internal_column_sources == output_column_sources
        {
            return None;
        }

        let internal_to_source =
            complete_moxel_source_format_order(format_count, internal_column_sources, false)?;
        let output_source_order =
            complete_moxel_source_format_order(format_count, output_column_sources, true)?;
        let mut source_to_internal = vec![0; format_count];
        for (internal_offset, source_format_index) in internal_to_source.iter().copied().enumerate()
        {
            let slot = source_to_internal.get_mut(source_format_index.checked_sub(1)?)?;
            if *slot != 0 {
                return None;
            }
            *slot = internal_offset + 1;
        }
        if source_to_internal.contains(&0) {
            return None;
        }

        Some(Self {
            source_to_internal,
            internal_to_source,
            output_source_order,
        })
    }

    fn len(&self) -> usize {
        self.internal_to_source.len()
    }

    fn internal_for_source(&self, source_format_index: usize) -> Option<usize> {
        source_format_index
            .checked_sub(1)
            .and_then(|index| self.source_to_internal.get(index))
            .copied()
            .filter(|format_index| *format_index > 0)
    }

    fn output_internal_indices(&self, format_count: usize) -> Option<Vec<usize>> {
        if format_count != self.len() || self.output_source_order.len() != format_count {
            return None;
        }
        let mut seen = BTreeSet::new();
        let mut output = Vec::with_capacity(format_count);
        for source_format_index in &self.output_source_order {
            let internal_format_index = self.internal_for_source(*source_format_index)?;
            if self
                .internal_to_source
                .get(internal_format_index - 1)
                .copied()
                != Some(*source_format_index)
                || !seen.insert(internal_format_index)
            {
                return None;
            }
            output.push(internal_format_index);
        }
        (output.len() == format_count).then_some(output)
    }
}

struct MoxelSourceFontMap {
    source_to_output: Vec<usize>,
    output_to_source: Vec<usize>,
}

impl MoxelSourceFontMap {
    // Sparse reconstruction permutes both fonts and format references.
    // It only applied to complete Absolute runs before template scale
    // expansion. A masked scale must not make a run eligible.
    fn eligible(fonts: &[MoxelFont], has_masked_scale: bool) -> bool {
        !has_masked_scale
            && fonts.len() >= 2
            && fonts.iter().all(|font| {
                font.kind == "Absolute"
                    && font.ref_name.is_none()
                    && font.face_name.is_some()
                    && font.height.is_some()
                    && font.scale.is_some()
            })
    }

    fn try_new(
        spreadsheet: &MoxelSpreadsheet,
        source_body_offset: usize,
        has_masked_scale: bool,
    ) -> Option<Self> {
        if !Self::eligible(&spreadsheet.fonts, has_masked_scale) {
            return None;
        }
        let font_count = spreadsheet.fonts.len();
        let mut seen = vec![false; font_count];
        let mut output_to_source = Vec::with_capacity(font_count);
        let format_indices = if source_body_offset > 0 {
            moxel_sparse_source_font_format_indices(
                spreadsheet.column_formats.len(),
                moxel_output_format_count(spreadsheet),
                source_body_offset,
            )?
        } else {
            moxel_output_format_indices(spreadsheet)
        };
        for source_font_index in format_indices
            .into_iter()
            .filter_map(|format_index| moxel_format_for_index(spreadsheet, format_index).font)
        {
            let source_slot = seen.get_mut(source_font_index)?;
            if !*source_slot {
                *source_slot = true;
                output_to_source.push(source_font_index);
            }
        }
        if output_to_source.len() != font_count
            || output_to_source.iter().copied().eq(0..font_count)
        {
            return None;
        }

        let mut source_to_output = vec![usize::MAX; font_count];
        for (output_font_index, source_font_index) in output_to_source.iter().copied().enumerate() {
            let output_slot = source_to_output.get_mut(source_font_index)?;
            if *output_slot != usize::MAX {
                return None;
            }
            *output_slot = output_font_index;
        }
        if source_to_output
            .iter()
            .enumerate()
            .any(|(source_font_index, output_font_index)| {
                output_to_source.get(*output_font_index).copied() != Some(source_font_index)
            })
        {
            return None;
        }

        Some(Self {
            source_to_output,
            output_to_source,
        })
    }

    fn output_for_source(&self, source_font_index: usize) -> Option<usize> {
        let output_font_index = self.source_to_output.get(source_font_index).copied()?;
        (self.output_to_source.get(output_font_index).copied() == Some(source_font_index))
            .then_some(output_font_index)
    }

    fn output_fonts(&self, fonts: &[MoxelFont]) -> Option<Vec<MoxelFont>> {
        if fonts.len() != self.source_to_output.len() || fonts.len() != self.output_to_source.len()
        {
            return None;
        }
        self.output_to_source
            .iter()
            .map(|source_font_index| fonts.get(*source_font_index).cloned())
            .collect()
    }

    fn output_format_font(&self, format: &MoxelFormat) -> Option<Option<usize>> {
        match format.font {
            Some(source_font_index) => Some(Some(self.output_for_source(source_font_index)?)),
            None => Some(None),
        }
    }
}

fn complete_moxel_source_format_order(
    format_count: usize,
    leading_sources: &[usize],
    default_source_last: bool,
) -> Option<Vec<usize>> {
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::with_capacity(format_count);
    for source_format_index in leading_sources {
        if *source_format_index == 0 || *source_format_index > format_count {
            return None;
        }
        if seen.insert(*source_format_index) {
            ordered.push(*source_format_index);
        }
    }
    // Source slot 1 is the implicit default and trails unselected table slots.
    let remaining_start = if default_source_last { 2 } else { 1 };
    for source_format_index in remaining_start..=format_count {
        if seen.insert(source_format_index) {
            ordered.push(source_format_index);
        }
    }
    if default_source_last && seen.insert(1) {
        ordered.push(1);
    }
    (ordered.len() == format_count).then_some(ordered)
}

#[derive(Clone)]
pub struct MoxelRow {
    pub index: usize,
    pub index_to: Option<usize>,
    pub format_index: usize,
    pub source_format_index: Option<usize>,
    pub columns_id: Option<String>,
    pub cells: Vec<MoxelCell>,
}

pub struct MoxelColumnSet {
    pub id: Option<String>,
    pub default_format_index: Option<usize>,
    /// The set's default-format reference exactly as the body stores it: a
    /// position in the document's source format table, or 0 for none.
    ///
    /// Evidence (native 1С:УТ 11.5.27.75, all 683 spreadsheet templates): of
    /// the 1810 column sets, the 1734 that store 0 publish no `<formatIndex>`
    /// and the 76 that store anything else all publish one - no exception in
    /// either direction.
    pub raw_default_format_index: usize,
    pub size: usize,
    pub columns: Vec<MoxelColumn>,
}

impl MoxelColumnSet {
    /// The stored reference as an option: `None` is the stored 0, which is the
    /// body's own way of saying the set names no format.
    pub fn source_default_format_index(&self) -> Option<usize> {
        (self.raw_default_format_index > 0).then_some(self.raw_default_format_index)
    }
}

pub struct MoxelColumn {
    pub index: i32,
    pub format_index: usize,
    pub source_format_index: Option<usize>,
}

#[derive(Clone)]
pub struct MoxelCell {
    pub column_index: usize,
    pub format_index: usize,
    pub source_format_index: Option<usize>,
    /// Every declared language of the cell's text list, in declaration
    /// order. Evidence (native ERP УХ 3.2.12.6, bilingual corpus): a cell
    /// text list declares as many `v8:item` entries as languages are
    /// configured (ru, en) and the platform publishes every one of them; an
    /// empty vec with `empty_text` unset means no text member is present at
    /// all, and an empty vec with `empty_text` set publishes a self-closed
    /// `<tl/>`/`<tfl/>`.
    pub text: Vec<MoxelLocalizedValue>,
    /// The text list carries a trailing `1`: the platform spells the same
    /// content `<tfl>` instead of `<tl>`.
    pub formatted_text: bool,
    pub parameter: Option<String>,
    pub detail_parameter: Option<String>,
    pub picture_parameter: Option<String>,
    /// Base64 payload of an embedded control, published as `<control>`.
    pub control: Option<String>,
    pub value: Option<MoxelCellValue>,
    pub detail_value: Option<MoxelCellValue>,
    pub note: Option<MoxelNote>,
    pub empty_text: bool,
}

#[derive(Clone)]
pub struct MoxelNote {
    pub format_index: usize,
    pub source_format_index: usize,
    pub text: Vec<MoxelLocalizedValue>,
    pub begin_row: i32,
    pub begin_row_offset: i32,
    pub end_row: i32,
    pub end_row_offset: i32,
    pub begin_column: i32,
    pub begin_column_offset: i32,
    pub end_column: i32,
    pub end_column_offset: i32,
    pub auto_size: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoxelLocalizedValue {
    pub lang: String,
    pub content: String,
}

/// The text child a published header/footer element carries.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 `Templates/*/Ext/Template.xml`
/// that decode as spreadsheets): the record's fourth field is a flag, and it is
/// the only thing that distinguishes the two spellings. `0` closes a four-field
/// record and publishes `<tl>`; `1` opens a fifth field and publishes `<tfl>`.
/// A `{0,ref}` record has no text child at all. All 522 records of the 87
/// publishing documents fall into exactly these three cases.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MoxelHeaderFooterText {
    /// `{0,ref}`: a bare format reference, published without a text child.
    Absent,
    /// `{16,ref,texts,0}`: published as `<tl>`.
    Plain,
    /// `{16,ref,texts,1,formatted}`: published as `<tfl>`.
    Formatted,
}

/// One published header/footer slot.
#[derive(Clone)]
pub struct MoxelHeaderFooter {
    /// The stored format reference. `0` publishes `<f>0</f>` verbatim; a
    /// non-zero reference has to be projected onto the output format table.
    pub source_format_ref: usize,
    pub text_kind: MoxelHeaderFooterText,
    pub text: Vec<MoxelLocalizedValue>,
}

#[derive(Clone)]
pub enum MoxelNamedItem {
    Cells(MoxelArea),
    Drawing { name: String, drawing_id: usize },
}

#[derive(Clone)]
pub struct MoxelArea {
    pub name: String,
    pub area_type: &'static str,
    pub begin_row: i32,
    pub end_row: i32,
    pub begin_column: i32,
    pub end_column: i32,
    pub columns_id: Option<String>,
}

pub struct MoxelVerticalGroup {
    pub begin_row: usize,
    pub end_row: usize,
    pub level: usize,
    /// Whether the group is expanded. The record stores the collapsed state, so
    /// this is its complement.
    ///
    /// Evidence (native 1С:УТ 11.5.27.75, all 683 spreadsheet templates): the
    /// 1703 group records split 1693 storing 0 and 10 storing 1, and exactly
    /// the 10 publish `<o>false</o>` - the other 1693 publish no `<o>` at all
    /// and no record in the corpus publishes `<o>true</o>`.
    pub open: bool,
    /// The group's own label, published as `<t>`. Empty when the record's
    /// own localized-value member (field 3) declares zero items -- see
    /// `parse_moxel_vertical_group`.
    pub text: Vec<MoxelLocalizedValue>,
    /// The record's sixth member, published as `<g>Begin</g>` when set.
    ///
    /// Evidence (native ERP УХ 3.2.12.6): `<g>` occurs six times in the whole
    /// stand -- all six inside
    /// `Reports/ИсполнениеКонтрактовГОЗ/Templates/ИсполнениеКонтрактов`,
    /// whose seven row groups store `1` in six records and `0` in the
    /// seventh, and whose one column group stores `0`. The platform publishes
    /// `<g>Begin</g>` for exactly the six that store `1`, and nothing for the
    /// other two. Every other group in the five corpora -- 223 332 `<vg>` on
    /// ERP УХ, 1 703 on 1С:УТ, 1 424 on Документооборот КОРП and 3 on БСП
    /// демо -- publishes no `<g>` at all, so a member the reader ignored
    /// entirely was right everywhere except in that one document. Only `0`
    /// and `1` are observed; another value is a typed refusal.
    pub group_begin: bool,
}

#[derive(Clone)]
pub struct MoxelMerge {
    pub row: i32,
    pub column: i32,
    pub height: i32,
    pub width: i32,
    pub columns_id: Option<String>,
}

/// A decoded MOXCEL font descriptor.
///
/// Every optional member is `None` when the descriptor's member mask does not
/// carry it, which is exactly when the platform omits the matching XML
/// attribute. A descriptor that sets no member at all is published as
/// `<font ref="..." kind="StyleItem"/>`.
#[derive(Clone)]
pub struct MoxelFont {
    pub ref_name: Option<String>,
    pub face_name: Option<String>,
    pub height: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strikeout: Option<bool>,
    pub kind: &'static str,
    pub scale: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoxelLine {
    pub gap: bool,
    pub style: &'static str,
    pub line_type: &'static str,
    pub width: usize,
}

impl MoxelLine {
    const UNSTYLED: Self = Self {
        gap: false,
        style: "",
        line_type: "",
        width: 0,
    };
}

/// Internal provenance carried until the final `MoxelLine` projection.
#[derive(Clone)]
pub struct ResolvedMoxelLine {
    pub line: MoxelLine,
    pub raw_parents: Vec<MoxelRawLineParent>,
    pub transformations: Vec<MoxelLineTransformation>,
    pub format_support: Vec<MoxelLineFormatSupport>,
    pub ambiguous: bool,
    pub fail_closed: bool,
}

impl std::ops::Deref for ResolvedMoxelLine {
    type Target = MoxelLine;

    fn deref(&self) -> &Self::Target {
        &self.line
    }
}

impl std::ops::DerefMut for ResolvedMoxelLine {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.line
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoxelRawLineParent {
    /// Field entry in the raw Moxel payload, never an output palette index.
    pub raw_entry_index: usize,
    /// Entry in the raw line table after non-line payload fields are removed.
    pub line_entry_index: usize,
    /// Exact UTF-8 byte span of the raw field in the native `{8,...}` body.
    pub span_start: usize,
    pub span_end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoxelLineBorderSlot {
    Border,
    Left,
    Top,
    Right,
    Bottom,
    Drawing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoxelLineFormatSupport {
    pub format_index: usize,
    pub border_slot: MoxelLineBorderSlot,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoxelLineTransformation {
    Truncated { reason: &'static str },
    DrawingOnlySelectedSource { source_index: usize },
    DefaultShift { reason: &'static str },
    Synthesized { reason: &'static str },
    PostNormalizer { reason: &'static str },
}

/// Receives one owned, final-palette line event.  The parser only materializes
/// this event when a caller opts in, so ordinary extraction retains its former
/// output-only path.
pub trait MoxelLineTraceSink {
    /// Reserves space before an owned trace event is materialized.  A false
    /// result is terminal for the current trace pass.
    fn try_reserve_event(&self) -> bool {
        true
    }

    fn record_moxel_line(&self, event: MoxelLineTraceEvent);
}

/// Additive, stable JSONL payload for a resolved MXL palette line.  Every
/// field comes from the carried `ResolvedMoxelLine`; it deliberately performs
/// no post-hoc XML/raw matching.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct MoxelLineTraceEvent {
    pub output_line_index: usize,
    pub raw_parents: Vec<MoxelRawLineParentTrace>,
    pub transformations: Vec<MoxelLineTransformationTrace>,
    pub format_support: Vec<MoxelLineFormatSupportTrace>,
    pub final_style: &'static str,
    pub final_type: &'static str,
    pub final_width: usize,
    pub final_gap: bool,
    pub ambiguous: bool,
    pub fail_closed: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct MoxelRawLineParentTrace {
    pub raw_entry_index: usize,
    pub line_entry_index: usize,
    pub span_start: usize,
    pub span_end: usize,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct MoxelLineFormatSupportTrace {
    pub format_index: usize,
    pub border_slot: &'static str,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct MoxelLineTransformationTrace {
    pub kind: &'static str,
    pub reason: Option<&'static str>,
    pub source_index: Option<usize>,
}

impl From<&ResolvedMoxelLine> for MoxelLineTraceEvent {
    fn from(line: &ResolvedMoxelLine) -> Self {
        Self {
            output_line_index: 0,
            raw_parents: line
                .raw_parents
                .iter()
                .map(|parent| MoxelRawLineParentTrace {
                    raw_entry_index: parent.raw_entry_index,
                    line_entry_index: parent.line_entry_index,
                    span_start: parent.span_start,
                    span_end: parent.span_end,
                })
                .collect(),
            transformations: line
                .transformations
                .iter()
                .map(MoxelLineTransformationTrace::from)
                .collect(),
            format_support: line
                .format_support
                .iter()
                .map(|support| MoxelLineFormatSupportTrace {
                    format_index: support.format_index,
                    border_slot: match support.border_slot {
                        MoxelLineBorderSlot::Border => "border",
                        MoxelLineBorderSlot::Left => "left",
                        MoxelLineBorderSlot::Top => "top",
                        MoxelLineBorderSlot::Right => "right",
                        MoxelLineBorderSlot::Bottom => "bottom",
                        MoxelLineBorderSlot::Drawing => "drawing",
                    },
                })
                .collect(),
            final_style: line.style,
            final_type: line.line_type,
            final_width: line.width,
            final_gap: line.gap,
            ambiguous: line.ambiguous,
            fail_closed: line.fail_closed,
        }
    }
}

impl From<&MoxelLineTransformation> for MoxelLineTransformationTrace {
    fn from(transformation: &MoxelLineTransformation) -> Self {
        match transformation {
            MoxelLineTransformation::Truncated { reason } => Self {
                kind: "truncated",
                reason: Some(reason),
                source_index: None,
            },
            MoxelLineTransformation::DrawingOnlySelectedSource { source_index } => Self {
                kind: "drawing_only_selected_source",
                reason: None,
                source_index: Some(*source_index),
            },
            MoxelLineTransformation::DefaultShift { reason } => Self {
                kind: "default_shift",
                reason: Some(reason),
                source_index: None,
            },
            MoxelLineTransformation::Synthesized { reason } => Self {
                kind: "synthesized",
                reason: Some(reason),
                source_index: None,
            },
            MoxelLineTransformation::PostNormalizer { reason } => Self {
                kind: "post_normalizer",
                reason: Some(reason),
                source_index: None,
            },
        }
    }
}

fn trace_final_moxel_lines(
    lines: &[ResolvedMoxelLine],
    trace_sink: Option<&dyn MoxelLineTraceSink>,
) {
    let Some(trace_sink) = trace_sink else {
        return;
    };
    for (output_line_index, resolved) in lines.iter().enumerate() {
        if !trace_sink.try_reserve_event() {
            break;
        }
        let mut event = MoxelLineTraceEvent::from(resolved);
        event.output_line_index = output_line_index;
        trace_sink.record_moxel_line(event);
    }
}

pub struct MoxelDrawing {
    pub id: usize,
    pub format_index: usize,
    pub begin_row: i32,
    pub begin_row_offset: i32,
    pub end_row: i32,
    pub end_row_offset: i32,
    pub begin_column: i32,
    pub begin_column_offset: i32,
    pub end_column: i32,
    pub end_column_offset: i32,
    pub auto_size: bool,
    pub z_order: usize,
    pub members: MoxelDrawingMembers,
    pub kind: MoxelDrawingKind,
}

/// The optional members the drawing's leading `{mask, formatIndex, ...}` record
/// carries, published between `formatIndex` and `beginRow`.
#[derive(Default)]
pub struct MoxelDrawingMembers {
    /// Every declared language of the drawing's text member, in declaration
    /// order. Same container the cell record uses (see `MoxelCell::text`);
    /// a bilingual drawing publishes one `v8:item` per configured language.
    pub text: Vec<MoxelLocalizedValue>,
    /// Whether the record carries the text member at all, which is a
    /// different question from whether that member has any language in it:
    /// a declared-but-empty container publishes `<text/>`.
    ///
    /// Evidence: pairing every stored drawing record of the ERP УХ 3.2.12.6
    /// templates whose storage this wave extracted against the published
    /// `<drawing>` block carrying its `<id>` -- 900 drawings paired -- splits
    /// three ways with no overlap. 801 records whose mask leaves bit 4 clear
    /// publish no `<text>` at all; 53 whose container is the declared-empty
    /// `{1,0}` publish `<text/>`; 7 whose container carries languages publish
    /// them. (The 19 records whose container is a parameter -- a sole item
    /// with an empty language -- publish `<parameter>` and no `<text>`, which
    /// is the case this reader already separates.)
    pub text_present: bool,
    pub parameter: Option<String>,
    pub value: Option<String>,
    pub detail_parameter: Option<String>,
}

// `Chart` and `GanttChart` hold their whole decoded record inline. Boxing them
// would change the payload type of public variants, which is not a lint fix.
#[allow(clippy::large_enum_variant)]
pub enum MoxelDrawingKind {
    /// The tail-less shape record, which publishes no
    /// element after `zOrder` and always publishes `pictureSize` `Stretch`.
    Shape(&'static str),
    /// Embedded OLE/ActiveX object drawing (kind `4`, type
    /// `621e95f1-064f-11d4-9400-008048da11f9` or 13-field nil-UUID form),
    /// which native 8.3.27.2214 publishes as `<drawingType>Object</drawingType>`
    /// with `pictureSize` `Stretch` and no element after `zOrder`.
    Object,
    Picture {
        picture_size: &'static str,
        picture_index: usize,
    },
    Chart(MoxelChart),
    GanttChart(MoxelGanttChart),
}

/// Stored kind and XML name of shapes with the same tail-less drawing layout.
/// Platform 8.3.27.2214 stores `{0,21},7,2,8,60,42,3,14,84,3,3,0` for
/// drawing 3 of `Макеты/Макет1`, published as `Ellipse`.
const MOXEL_SHAPES: &[(&str, &str)] = &[
    ("1", "Line"),
    ("2", "Rectangle"),
    ("3", "Text"),
    ("7", "Ellipse"),
];

/// Stored kind of a tail-less MOXCEL shape with this XML drawing type.
pub fn moxel_shape_code(xml_type: &str) -> Option<&'static str> {
    MOXEL_SHAPES
        .iter()
        .find_map(|&(code, name)| (name == xml_type).then_some(code))
}

fn moxel_shape_name(stored_code: &str) -> Option<&'static str> {
    MOXEL_SHAPES
        .iter()
        .find_map(|&(code, name)| (code == stored_code).then_some(name))
}

/// `GanttChart`'s own wrapper: `{19, field[1..33)}` -- `field[1]` is the same
/// `{0,{11},{74,...}}` triple `Chart` stores (`chart` below, parsed by the
/// same `parse_moxel_chart`), `field[2..33)` are GanttChart-specific.
///
/// Evidence: native UT 11.5.27.75's two `GanttChart` templates
/// (`АнализЖурналаРегистрации/ПродолжительностьРаботыРегламентныхЗаданий`,
/// `elementsIsInit == true`, and `ДлительностьОтложенногоОбновления/
/// ДиаграммаГанта`, `elementsIsInit == false`) are the only two examples in
/// the corpus. Every field below is one this reader either observed vary
/// between the two or a fixed-position sub-structure it decomposes to reach
/// one that does; every other member of the raw wrapper (roughly two thirds
/// of it) is unread and validated as a literal in `parse_moxel_gantt_chart`,
/// same treatment as `MoxelChart`'s own literal-heavy fields.
pub struct MoxelGanttChart {
    chart: MoxelChart,
    points_base_data: String,
    points_auto_text: bool,
    series_base_data: String,
    series_auto_text: bool,
    draw_empty: bool,
    time_scale: MoxelGanttTimeScale,
    back_interval_ticks: u64,
    keep_scale_variant: &'static str,
    fixed_variant_measure: &'static str,
    auto_full_interval: bool,
    full_interval_begin: String,
    full_interval_end: String,
    visual_begin: String,
    interval_draw_type: &'static str,
    vertical_scroll_enable: bool,
    outbound_color: String,
    links_color: String,
    show_points_text: &'static str,
    tail: ibcmd_schema::gantt::GanttTail,
    xml_2_22: bool,
}

pub struct MoxelChart {
    /// `labelsColor`, `bkgColor`, `ttlColor`, `legColor`, `chColor`,
    /// `ttlTxtColor`, `legTxtColor` and `chTxtColor`, read from `tail[8]`,
    /// `[21]`, `[23]`, `[25]`, `[27]`, `[28]`, `[29]` and `[30]`.
    front_colors: Vec<String>,
    series_cur_id: usize,
    points_cur_id: usize,
    is_series_design: bool,
    real_series: Vec<MoxelChartSeries>,
    real_extra_series: MoxelChartSeries,
    is_points_design: bool,
    real_points: Vec<MoxelChartPoint>,
    cur_series: isize,
    cur_point: usize,
    chart_type: &'static str,
    labels_location: &'static str,
    title: Vec<MoxelLocalizedValue>,
    is_show_title: bool,
    is_show_legend: bool,
    /// Existing name-projection exclusion inferred from a named palette.
    /// This remains a real-series exclusion, not a target-language selector.
    /// Explicit mandatory extra-series publication is independent of palette.
    /// See `push_moxel_chart_series_text_xml`.
    has_extended_scales: bool,
    is_title_init: bool,
    border: MoxelChartBorder,
    border_color: String,
    ttl_border_color: String,
    lg_border_color: String,
    ch_border_color: String,
    transparent_title: bool,
    transparent_legend: bool,
    legend_placement: Option<&'static str>,
    plot_placement: Option<&'static str>,
    title_placement: Option<&'static str>,
    ttl_border: MoxelChartBorder,
    lg_border: MoxelChartBorder,
    ch_border: MoxelChartBorder,
    transparent: bool,
    ttl_font: MoxelFont,
    leg_font: MoxelFont,
    ch_font: MoxelFont,
    scale_color: String,
    values_scale_format: Vec<MoxelLocalizedValue>,
    is_auto_series_name: bool,
    is_auto_point_name: bool,
    max_series: usize,
    base_val: usize,
    is_outline: bool,
    /// Animation mode at `post[20]` (0 = Auto, 2 = DontUse).
    animation_auto: bool,
    rebuild_time: usize,
    legend_scroll_enable: bool,
    is_randomized_new_values: bool,
    gauge_bands: Vec<MoxelChartGaugeBand>,
    gauge_thickness: usize,
    gauge_bush_thickness: usize,
    auto_max_value: bool,
    user_max_value: String,
    auto_min_value: bool,
    user_min_value: String,
    elements_is_init: bool,
    real_data_items: Vec<MoxelChartDataItem>,
    spline_strain: usize,
    translucence_percent: String,
    funnel_neck_height_percent: String,
    funnel_neck_width_percent: String,
    funnel_gap_sum_percent: String,
    elements_chart: MoxelChartRectangle,
    elements_legend: MoxelChartRectangle,
    elements_title: MoxelChartRectangle,
    values_axis: MoxelChartAxis,
    points_axis: MoxelChartAxis,
    /// `post[1]`, the same code `pointsScale`'s own record carries in its
    /// orientation slot. See `moxel_chart_labels_orientation`.
    x_labels_orientation: Option<&'static str>,
    /// `post[rectangle_start + 16]` and `post[rectangle_start + 17]`: the
    /// document's own colour palette and its reference-bands palette. See
    /// `parse_moxel_chart_palette`.
    color_palette: MoxelChartPalette,
    reference_bands_palette: MoxelChartPalette,
    points_scale: MoxelChartScale,
    values_scale: MoxelChartScale,
    is_show_scale: bool,
    is_show_scale_vl: bool,
    is_show_series_scale: bool,
    is_show_points_scale: bool,
    is_show_values_scale: bool,
}

/// A `{0,<palette code>,<gradient start colour>,{3,4,{0}},0,0}` record.
///
/// Code `14` is "no palette named": the chart publishes
/// `<d3p1:paletteKind>Auto</d3p1:paletteKind>` and no
/// `colorPaletteDescription` block at all. Any other code names a palette,
/// which the chart publishes twice -- once as `paletteKind` and once as the
/// block's `colorPalette` -- and the block also carries the gradient start
/// colour when the record's third member is not `auto`.
///
/// Evidence: all 58 chart records of the stand paired against the
/// `<object xsi:type="d3p1:Chart">`/`<d3p1:chart>` block of the same
/// `Template.xml`, plus twelve one-element seed variants of
/// `МакетФакторныйАнализВодопад`. See
/// `docs/evidence/form-chart-legend-list-and-placements-20260827.md`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct MoxelChartPalette {
    name: Option<&'static str>,
    gradient_start_color: Option<String>,
}

/// One of the three scale records (`pointsScale`, `valuesScale`,
/// `seriesScale`) the chart carries at `axes_position + 12`, `+ 13` and
/// `+ 14`.
///
/// The record is 22 members, or 23 when member 8 declares a grid-line
/// record inserted at member 9. Everything the block publishes is optional
/// and each child has its own member; a record whose every child is at its
/// default publishes no block at all.
#[derive(Clone, Default)]
pub struct MoxelChartScale {
    grid_lines_show_mode: Option<&'static str>,
    grid_line: Option<(usize, &'static str)>,
    label_font: Option<MoxelFont>,
    label_color: Option<String>,
    label_orientation: Option<&'static str>,
    label_format: Vec<MoxelLocalizedValue>,
}

impl MoxelChartScale {
    fn is_empty(&self) -> bool {
        self.grid_lines_show_mode.is_none()
            && self.grid_line.is_none()
            && self.label_font.is_none()
            && self.label_color.is_none()
            && self.label_orientation.is_none()
            && self.label_format.is_empty()
    }
}

/// `ttlBorder`/`lgBorder`/`chBorder`'s own width and style, decoded from the
/// `{3,0,{0},<style>,<width>,0,48312c09-257f-4b29-b280-284dd89efc1e}` record
/// each carries (`ttlBorderColor`/`lgBorderColor`/`chBorderColor` sit in the
/// adjacent slot as a separate `{3,3,{-22}}` "style:BorderColor" token, not
/// part of this record). Evidence: native UT 11.5.27.75's two `GanttChart`
/// templates prove three independent values across the two records observed
/// (`ttlBorder` `0`/`WithoutBorder` in both, `lgBorder` `0`/`WithoutBorder`
/// then `1`/`WithoutBorder`, `chBorder` `1`/`Single` in both) against the
/// pre-existing corpus's uniform `0`/`WithoutBorder` for all three -- a
/// single hard-coded literal cannot spell all of these at once.
#[derive(Clone, Copy)]
pub struct MoxelChartBorder {
    width: usize,
    style: &'static str,
}

pub struct MoxelChartSeries {
    id: usize,
    color: String,
    line: MoxelChartLine,
    marker: &'static str,
    text: Vec<MoxelLocalizedValue>,
    str_is_changed: bool,
    is_expand: bool,
    is_indicator: bool,
    color_priority: bool,
}

pub struct MoxelChartPoint {
    id: usize,
    color: String,
    line: MoxelChartLine,
    marker: &'static str,
    text: Vec<MoxelLocalizedValue>,
    str_is_changed: bool,
    is_expand: bool,
    is_indicator: bool,
    color_priority: bool,
}

pub struct MoxelChartLine {
    width: usize,
}

pub struct MoxelChartGaugeBand {
    begin: String,
    end: String,
    back_color: String,
    text: Vec<MoxelLocalizedValue>,
    tooltip: Vec<MoxelLocalizedValue>,
}

pub struct MoxelChartDataItem {
    /// The XSD type the stored value names for itself.
    value_type: &'static str,
    value: String,
    /// A `<valData>` whose stored value is the empty string is published
    /// self-closed; every other one carries its text.
    value_is_empty: bool,
    tooltip: String,
}

pub struct MoxelChartRectangle {
    left: String,
    right: String,
    top: String,
    bottom: String,
}

#[derive(Default)]
pub struct MoxelChartAxis {
    base_value: Option<String>,
    min_value: Option<String>,
    max_value: Option<String>,
    min_detection: bool,
    max_detection: bool,
}

pub struct MoxelPicture {
    pub index: usize,
    pub ref_name: Option<String>,
    pub payload: Option<String>,
    /// The record's seventh member, which decides whether the published element
    /// carries `t="false"` at all.
    pub transparency: usize,
    /// The record's fifth and sixth members: the coordinates of the pixel whose
    /// colour the picture is drawn transparent in, or `None` for the `-1,-1`
    /// pair that names no pixel.
    ///
    /// Evidence: pairing every stored picture record of the ERP УХ 3.2.12.6
    /// templates whose storage this wave extracted with the `<picture>` element
    /// that publishes it splits 375 records three ways with no exception --
    /// 365 store `0` with `-1,-1` and publish `t="false"`; nine store `1` with
    /// a real coordinate pair and publish `tx="…" ty="…"` and no `t`
    /// (`Documents/ЗаявлениеВФССОВозмещенииРасходовНаПогребение/Templates/
    /// ЗаявлениеВФССПогребение_2012` carries two of them, `185,70` and
    /// `84,48`); and 1С:УТ 11.5.27.75's `DataProcessors/ПроверкаКонтрагента/
    /// Templates/ФакторыРиска` stores `1` with `-1,-1` and publishes neither
    /// attribute. So the flag decides `t` and the coordinate pair decides
    /// `tx`/`ty`, independently.
    pub transparent_pixel: Option<(i64, i64)>,
}

#[derive(Clone, Default)]
pub struct MoxelPrintSettings {
    pub page_orientation: Option<&'static str>,
    pub scale: Option<usize>,
    pub collate: Option<bool>,
    pub copies: Option<usize>,
    pub per_page: Option<usize>,
    pub top_margin: Option<usize>,
    pub left_margin: Option<usize>,
    pub bottom_margin: Option<usize>,
    pub right_margin: Option<usize>,
    pub header_size: Option<usize>,
    pub footer_size: Option<usize>,
    pub fit_to_page: Option<bool>,
    pub black_and_white: Option<bool>,
    pub printer_name: Option<String>,
    pub paper: Option<usize>,
    pub page_size: Option<String>,
    pub paper_source: Option<usize>,
    /// Page geometry is a decimal, not an integer: key 16 stores `60.5` in
    /// three of the corpus's 56 print-settings records, and reading the whole
    /// record through `usize` refused all of them - with them the entire
    /// `<printSettings>` element, twenty members, in every document that
    /// carries that record. The token is published as stored.
    pub page_width: Option<String>,
    pub page_height: Option<String>,
    pub duplex_type: Option<&'static str>,
    pub page_placement_alternation: Option<&'static str>,
    /// Key 21, published as `<firstPageNumber>` behind
    /// `<pagePlacementAlternation>`, exactly where its key sits in the record.
    ///
    /// Evidence: `Documents/РегистрацияДефекта/Templates/
    /// ПФ_MXL_ДефектнаяВедомость` of ERP УХ 3.2.12.6 stores fourteen keys --
    /// `1,2,5,6,7,8,9,10,11,12,14,19,20,21` -- and the platform publishes
    /// exactly fourteen members, the last of them
    /// `<firstPageNumber>0</firstPageNumber>`. The key was outside this
    /// reader's domain, and a key outside the domain refuses the whole record
    /// by design, so the document lost its entire `<printSettings>`.
    pub first_page_number: Option<usize>,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct MoxelFormat {
    pub font: Option<usize>,
    pub border: Option<usize>,
    pub left_border: Option<usize>,
    pub top_border: Option<usize>,
    pub right_border: Option<usize>,
    pub bottom_border: Option<usize>,
    pub height: Option<i32>,
    pub border_color: Option<String>,
    pub width: Option<usize>,
    pub width_weight_factor: Option<usize>,
    pub horizontal_alignment: Option<&'static str>,
    pub vertical_alignment: Option<&'static str>,
    pub back_color: Option<String>,
    pub pattern_color: Option<String>,
    pub pattern: Option<&'static str>,
    pub text_color: Option<String>,
    pub text_placement: Option<&'static str>,
    pub text_orientation: Option<usize>,
    pub fill_type: Option<&'static str>,
    pub number_format_present: bool,
    pub number_format: Vec<MoxelLocalizedValue>,
    pub edit_format_present: bool,
    pub edit_format: Vec<MoxelLocalizedValue>,
    pub contains_value: Option<bool>,
    pub value_type_index: Option<usize>,
    pub control_type_index: Option<usize>,
    pub drawing_border: Option<usize>,
    /// Whether the drawing this format decorates is printed. Member 4 of a
    /// drawing-referenced record, the slot an ordinary record spends on
    /// `bottomBorder`; the platform publishes it first, before `drawingBorder`.
    /// Evidence (native 1С:УТ 11.5.27.75, all 683 spreadsheet documents): three
    /// records publish `<print>`, all three store 1 and all three publish
    /// `false`, and no drawing-referenced record anywhere in the corpus
    /// publishes a `bottomBorder`. The inverted spelling is the one
    /// `protection` (member 16) already carries.
    pub print: Option<bool>,
    /// The four `drawingHave*Border` flags, still packed. Member 3 of a
    /// drawing-referenced record, the slot an ordinary record spends on
    /// `rightBorder`. Evidence: 17 records publish the four flags, our reader
    /// published a `rightBorder` of 2, 0 or 15 for exactly those 17, and no
    /// drawing-referenced record in the corpus publishes a `rightBorder`.
    /// Mask 2 is the one that separates the members, publishing `top` alone, so
    /// `top` weighs 2 and the remaining three follow publication order; masks 0
    /// and 15 cannot separate them and the corpus holds no other value.
    pub drawing_have_borders: Option<usize>,
    /// Member 40, published between `width` and `widthWeightFactor`. Evidence:
    /// nine records publish `<autoWidthCalculation>true</autoWidthCalculation>`
    /// and each stores member 40 as 1 next to the `width` (member 7) and
    /// `widthWeightFactor` (member 41) it is published between; the bit was
    /// the one hole left in the supported-member list between 39 and 41.
    pub auto_width_calculation: Option<bool>,
    pub by_selected_columns: Option<bool>,
    pub details_use: Option<&'static str>,
    pub mark_negatives: Option<bool>,
    pub hyper_link: Option<bool>,
    pub auto_mark_incomplete: Option<bool>,
    pub mark_incomplete: Option<bool>,
    pub protection: Option<bool>,
    pub hidden: Option<bool>,
    pub indent: Option<usize>,
    pub auto_indent: Option<usize>,
    pub column_size_change: Option<&'static str>,
    /// `<mask>` is a localized value, not an enumeration: format member 34
    /// indexes the document's own mask table. Evidence (native 1С:УТ
    /// 11.5.27.75, all 683 MOXCEL spreadsheet templates): 1379 published masks
    /// are the empty `<mask/>` and 37 carry an `<v8:item>` payload - `0`, `1`,
    /// `2`, `3`, `9`, `13`, `999`, `9999`, `9999999999`. Reading member 34 as
    /// an enumeration whose only value was `0 => <mask/>` dropped all 37.
    pub mask_index: Option<usize>,
    pub pic_index: Option<usize>,
    pub picture_size_mode: Option<&'static str>,
    pub pic_horizontal_alignment: Option<&'static str>,
    pub pic_vertical_alignment: Option<&'static str>,
    pub text_position: Option<&'static str>,
    pub left_margin: Option<usize>,
    pub top_margin: Option<usize>,
    pub right_margin: Option<usize>,
    pub bottom_margin: Option<usize>,
}

impl MoxelFormat {
    pub fn is_empty(&self) -> bool {
        self.font.is_none()
            && self.border.is_none()
            && self.left_border.is_none()
            && self.top_border.is_none()
            && self.right_border.is_none()
            && self.bottom_border.is_none()
            && self.height.is_none()
            && self.border_color.is_none()
            && self.width.is_none()
            && self.width_weight_factor.is_none()
            && self.horizontal_alignment.is_none()
            && self.vertical_alignment.is_none()
            && self.back_color.is_none()
            && self.pattern_color.is_none()
            && self.pattern.is_none()
            && self.text_color.is_none()
            && self.text_placement.is_none()
            && self.text_orientation.is_none()
            && self.fill_type.is_none()
            && !self.number_format_present
            && self.number_format.is_empty()
            && !self.edit_format_present
            && self.edit_format.is_empty()
            && self.contains_value.is_none()
            && self.value_type_index.is_none()
            && self.control_type_index.is_none()
            && self.drawing_border.is_none()
            && self.print.is_none()
            && self.drawing_have_borders.is_none()
            && self.auto_width_calculation.is_none()
            && self.by_selected_columns.is_none()
            && self.details_use.is_none()
            && self.mark_negatives.is_none()
            && self.hyper_link.is_none()
            && self.auto_mark_incomplete.is_none()
            && self.mark_incomplete.is_none()
            && self.protection.is_none()
            && self.hidden.is_none()
            && self.indent.is_none()
            && self.auto_indent.is_none()
            && self.column_size_change.is_none()
            && self.mask_index.is_none()
            && self.pic_index.is_none()
            && self.picture_size_mode.is_none()
            && self.pic_horizontal_alignment.is_none()
            && self.pic_vertical_alignment.is_none()
            && self.text_position.is_none()
            && self.left_margin.is_none()
            && self.top_margin.is_none()
            && self.right_margin.is_none()
            && self.bottom_margin.is_none()
    }
}

pub fn resolve_existing_moxel_default_format_index(
    column_formats: &[MoxelFormat],
    formats: &[MoxelFormat],
    default_format: &MoxelFormat,
    default_format_width: Option<usize>,
) -> Option<(usize, bool)> {
    let all_formats = column_formats
        .iter()
        .chain(formats.iter())
        .cloned()
        .collect::<Vec<_>>();
    let mut target = default_format.clone();
    if target.width.is_none() {
        target.width = default_format_width;
    }
    if target.is_empty() {
        return None;
    }
    let preferred_target_exact = if default_format.is_empty() && default_format_width.is_some() {
        Some(MoxelFormat {
            font: Some(0),
            width: default_format_width,
            ..MoxelFormat::default()
        })
    } else {
        None
    };
    let target_exact = target;
    let last_exact_match = |target: &MoxelFormat| {
        all_formats
            .iter()
            .enumerate()
            .filter_map(|(index, format)| (format == target).then_some(index + 1))
            .next_back()
    };
    preferred_target_exact
        .as_ref()
        .and_then(|target| last_exact_match(target).map(|index| (index, true)))
        .or_else(|| last_exact_match(&target_exact).map(|index| (index, false)))
}

/// The stand-in for callers that carry no generated-type index: an empty one
/// leaves every `{"#",<uuid>}` value type on its identity form, which is what
/// those callers published before the index existed.
pub static NO_MOXEL_GENERATED_TYPES: std::sync::LazyLock<BTreeMap<String, String>> =
    std::sync::LazyLock::new(BTreeMap::new);

/// The diagnostic of a compressed MOXCEL container the root's codec could not
/// decode.
pub fn binary_container_diagnostic(message: impl Into<String>) -> MxlDiagnostic {
    MxlDiagnostic::decoder("mxl.decoder.binary-container", message)
}

/// Builds canonical spreadsheet IR from a decoded MOXCEL body and projects it
/// to the already-evidenced XML writer. The root's entry points
/// (`mssql_dump::try_extract_moxel_spreadsheet_xml` and its siblings) decode
/// the container and hand the body text here; every split of a long slice of
/// `text` is remembered for the conversion.
pub fn extract_moxel_body_xml(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    generated_types: &BTreeMap<String, String>,
    builtin_type_reference: BuiltinTypeReference,
    standard_picture_name: fn(&str) -> Option<&'static str>,
    trace_sink: Option<&dyn MoxelLineTraceSink>,
) -> Result<String, MxlDiagnostic> {
    extract_moxel_body_xml_with_policy(
        text,
        object_refs,
        generated_types,
        builtin_type_reference,
        standard_picture_name,
        trace_sink,
        MoxelChartSeriesAutomaticName::Stored,
    )
}

/// Decode the same body with an explicitly selected generated-label policy.
/// Built-in type resolution and trace custody are identical to the Stored route.
pub fn extract_moxel_body_xml_with_policy(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    generated_types: &BTreeMap<String, String>,
    builtin_type_reference: BuiltinTypeReference,
    standard_picture_name: fn(&str) -> Option<&'static str>,
    trace_sink: Option<&dyn MoxelLineTraceSink>,
    policy: MoxelChartSeriesAutomaticName,
) -> Result<String, MxlDiagnostic> {
    extract_moxel_body_xml_with_layout(
        text,
        object_refs,
        generated_types,
        builtin_type_reference,
        standard_picture_name,
        trace_sink,
        policy,
        AbsoluteFontScale::PreserveMask,
        false,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AbsoluteFontScale {
    Stored,
    OmitDefault,
    /// Standalone decoders, embedded sheets and external XML 2.20/2.21.
    PreserveMask,
    /// External XML 2.22 historically filled missing scales after decoding.
    ExternalExplicit,
}

#[allow(clippy::too_many_arguments)]
pub fn extract_moxel_body_xml_with_layout(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    generated_types: &BTreeMap<String, String>,
    builtin_type_reference: BuiltinTypeReference,
    standard_picture_name: fn(&str) -> Option<&'static str>,
    trace_sink: Option<&dyn MoxelLineTraceSink>,
    policy: MoxelChartSeriesAutomaticName,
    font_scale: AbsoluteFontScale,
    xml_2_22: bool,
) -> Result<String, MxlDiagnostic> {
    let _scope = SplitCacheScope::new(text);
    let mut decoded = decode_moxel_spreadsheet_ir(
        text,
        object_refs,
        generated_types,
        MoxelDecodeOptions {
            builtin_type_reference,
            standard_picture_name,
            font_scale,
        },
        trace_sink,
    )?;
    if xml_2_22 {
        apply_gantt_xml_2_22(&mut decoded.spreadsheet);
    }
    // Keep default omission out of sparse font index reconstruction.
    apply_absolute_font_scale(&mut decoded.spreadsheet, font_scale);
    write_moxel_spreadsheet_xml_with_policy(&decoded, policy)
}

pub fn apply_gantt_xml_2_22(spreadsheet: &mut MoxelSpreadsheet) {
    for drawing in &mut spreadsheet.drawings {
        if let MoxelDrawingKind::GanttChart(chart) = &mut drawing.kind {
            chart.xml_2_22 = true;
        }
    }
    if let Some(base_sheet) = spreadsheet.base_sheet.as_deref_mut() {
        apply_gantt_xml_2_22(base_sheet);
    }
}

fn apply_absolute_font_scale(spreadsheet: &mut MoxelSpreadsheet, policy: AbsoluteFontScale) {
    if matches!(
        policy,
        AbsoluteFontScale::Stored | AbsoluteFontScale::PreserveMask
    ) {
        return;
    }
    for font in &mut spreadsheet.fonts {
        if font.kind == "Absolute" {
            match policy {
                AbsoluteFontScale::OmitDefault if font.scale == Some(100) => font.scale = None,
                AbsoluteFontScale::ExternalExplicit => {
                    font.scale.get_or_insert(100);
                }
                _ => {}
            }
        }
    }
    if let Some(base_sheet) = spreadsheet.base_sheet.as_deref_mut() {
        apply_absolute_font_scale(base_sheet, policy);
    }
}

/// Builds the bounded canonical hand-off without introducing any XML QName or
/// ordering decision into the decoder. Palette slots and canonical/XML format
/// identity are captured before the writer is called.
fn decode_moxel_spreadsheet_ir(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    generated_types: &BTreeMap<String, String>,
    options: MoxelDecodeOptions,
    trace_sink: Option<&dyn MoxelLineTraceSink>,
) -> Result<DecodedMoxelSpreadsheet, MxlDiagnostic> {
    // The palette is read off the same root fields the spreadsheet is.
    let mut palette = None;
    let spreadsheet = parse_moxel_spreadsheet_text_with_depth(
        text,
        object_refs,
        generated_types,
        options,
        trace_sink,
        Some(&mut palette),
        0,
    )?
    .ok_or_else(|| {
        MxlDiagnostic::decoder(
            "mxl.decoder.canonical-ir",
            "native MOXCEL body could not be decoded into supported spreadsheet IR",
        )
    })?;
    let palette = palette.ok_or_else(|| {
        MxlDiagnostic::decoder(
            "mxl.decoder.canonical-ir",
            "native MOXCEL body has no complete root field list",
        )
    })?;
    let write_plan = moxel_spreadsheet_write_plan(&spreadsheet, palette)?;
    Ok(DecodedMoxelSpreadsheet {
        spreadsheet,
        write_plan,
    })
}

fn write_moxel_spreadsheet_xml_with_policy(
    decoded: &DecodedMoxelSpreadsheet,
    policy: MoxelChartSeriesAutomaticName,
) -> Result<String, MxlDiagnostic> {
    format_moxel_spreadsheet_xml_with_plan(&decoded.spreadsheet, &decoded.write_plan, policy)
}

fn moxel_spreadsheet_write_plan(
    spreadsheet: &MoxelSpreadsheet,
    palette: MxlPaletteProvenance,
) -> Result<MxlSpreadsheetWritePlan, MxlDiagnostic> {
    let format_count = moxel_output_format_count(spreadsheet);
    let output_format_indices = moxel_output_format_indices(spreadsheet);
    let output_format_index_map = moxel_output_format_index_map(&output_format_indices);
    let format_map = if output_format_indices
        .iter()
        .enumerate()
        .all(|(offset, canonical_index)| *canonical_index == offset + 1)
    {
        MxlFormatReferenceMap::identity(format_count)
    } else {
        let canonical_to_xml = output_format_index_map.clone();
        let xml_to_canonical = output_format_indices
            .iter()
            .enumerate()
            .map(|(offset, canonical_index)| (offset + 1, *canonical_index))
            .collect();
        MxlFormatReferenceMap::explicit(canonical_to_xml, xml_to_canonical)?
    };
    MxlSpreadsheetWritePlan::new(
        palette,
        format_map,
        output_format_indices,
        output_format_index_map,
        format_count,
    )
}

pub fn parse_moxel_spreadsheet_text(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    builtin_type_reference: BuiltinTypeReference,
) -> Option<MoxelSpreadsheet> {
    try_parse_moxel_spreadsheet_text(text, object_refs, builtin_type_reference)
        .ok()
        .flatten()
}

/// Keeps an unsupported palette distinct from legacy bodies that do not
/// decode as a spreadsheet. Embedded documents must retain and reject Err.
pub fn try_parse_moxel_spreadsheet_text(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    builtin_type_reference: BuiltinTypeReference,
) -> Result<Option<MoxelSpreadsheet>, MxlDiagnostic> {
    let _scope = SplitCacheScope::new(text);
    parse_moxel_spreadsheet_text_with_depth(
        text,
        object_refs,
        &NO_MOXEL_GENERATED_TYPES,
        MoxelDecodeOptions {
            builtin_type_reference,
            standard_picture_name: |_| None,
            font_scale: AbsoluteFontScale::PreserveMask,
        },
        None,
        None,
        0,
    )
}

fn strip_moxel_base_sheet_tail(
    fields: Vec<&str>,
) -> (Vec<&str>, Option<(&str, MoxelExtensionMethod)>) {
    let len = fields.len();
    if len < 10 {
        return (fields, None);
    }
    if fields[len - 1].trim() != "0"
        || fields[len - 2].trim() != "0"
        || fields[len - 3].trim() != "0"
        || fields[len - 6].trim() != "1"
    {
        return (fields, None);
    }
    let extension_method = match fields[len - 4].trim() {
        "0" => MoxelExtensionMethod::Replace,
        "1" => MoxelExtensionMethod::Merge,
        _ => return (fields, None),
    };
    let candidate = fields[len - 5].trim();
    if !candidate.starts_with('{') {
        return (fields, None);
    }
    let is_moxel_root = split_braced_bytes(candidate, 0)
        .and_then(|inner| inner.first().map(|field| field.trim() == "8"))
        .unwrap_or(false);
    if !is_moxel_root {
        return (fields, None);
    }
    let mut trimmed = fields;
    trimmed.truncate(len - 6);
    (trimmed, Some((candidate, extension_method)))
}

fn parse_moxel_spreadsheet_text_with_depth(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    generated_types: &BTreeMap<String, String>,
    options: MoxelDecodeOptions,
    trace_sink: Option<&dyn MoxelLineTraceSink>,
    palette: Option<&mut Option<MxlPaletteProvenance>>,
    depth: usize,
) -> Result<Option<MoxelSpreadsheet>, MxlDiagnostic> {
    let body = text.trim_start_matches('\u{feff}');
    let Some(raw_fields) = split_braced_bytes(body, 0) else {
        return Ok(None);
    };
    if raw_fields.first().map(|field| field.trim()) != Some("8") {
        return Ok(None);
    }
    let (fields, base_sheet_tail) = strip_moxel_base_sheet_tail(raw_fields);
    let _root_shapes = RootShapesScope::new(&fields);
    // A present but undecodable palette must not become a compact-style
    // fallback: palette index zero can name a web colour, not a tooltip.
    locate_moxel_style_ref_palette_span(&fields, object_refs).map_err(|()| {
        MxlDiagnostic::decoder(
            "mxl.decoder.canonical-ir",
            "native MOXCEL palette contains a colour code the vocabulary cannot name",
        )
    })?;
    if !moxel_palette_overrides_are_supported(&fields, object_refs) {
        return Err(MxlDiagnostic::decoder(
            "mxl.decoder.canonical-ir",
            "native MOXCEL palette override contains an unsupported colour reference",
        ));
    }
    // A drawing the reader cannot decode is a lost shape, not an absent one:
    // the record says a `<drawing>` the document carries, so the whole decode
    // fails instead of exporting the document without it.
    if let Some(rejected) = moxel_undecodable_drawing(&fields, object_refs) {
        return Err(MxlDiagnostic::decoder(
            "mxl.decoder.canonical-ir",
            format!("native MOXCEL drawing record cannot be decoded: {rejected}"),
        ));
    }
    let fonts = parse_moxel_fonts_with_scale(&fields, object_refs, options.font_scale)?;
    let Some(mut spreadsheet) = parse_moxel_spreadsheet_fields(
        body,
        fields,
        fonts,
        object_refs,
        generated_types,
        options,
        trace_sink,
        palette,
    ) else {
        return Ok(None);
    };
    if let Some((base_text, extension_method)) = base_sheet_tail {
        if depth > 0 {
            return Err(MxlDiagnostic::decoder(
                "mxl.decoder.canonical-ir",
                "nested MOXCEL baseSheet inside baseSheet is not supported",
            ));
        }
        let base_sheet = parse_moxel_spreadsheet_text_with_depth(
            base_text,
            object_refs,
            generated_types,
            options,
            None,
            None,
            depth + 1,
        )?
        .ok_or_else(|| {
            MxlDiagnostic::decoder(
                "mxl.decoder.canonical-ir",
                "native MOXCEL baseSheet body could not be decoded into supported spreadsheet IR",
            )
        })?;
        spreadsheet.base_sheet = Some(Box::new(base_sheet));
        spreadsheet.extension_method = Some(extension_method);
    }
    Ok(Some(spreadsheet))
}

#[derive(Clone, Copy)]
struct MoxelDecodeOptions {
    font_scale: AbsoluteFontScale,
    builtin_type_reference: BuiltinTypeReference,
    standard_picture_name: fn(&str) -> Option<&'static str>,
}

#[allow(
    clippy::too_many_arguments,
    reason = "font admission is fallible before the optional sheet decoder"
)]
fn parse_moxel_spreadsheet_fields(
    body: &str,
    fields: Vec<&str>,
    DecodedFonts {
        fonts,
        has_masked_scale,
        unresolved_font_styles,
    }: DecodedFonts,
    object_refs: &BTreeMap<String, String>,
    generated_types: &BTreeMap<String, String>,
    options: MoxelDecodeOptions,
    trace_sink: Option<&dyn MoxelLineTraceSink>,
    palette: Option<&mut Option<MxlPaletteProvenance>>,
) -> Option<MoxelSpreadsheet> {
    let MoxelDecodeOptions {
        font_scale: _,
        builtin_type_reference,
        standard_picture_name,
    } = options;
    let raw_declared_column_count = fields.get(2)?.trim().parse::<usize>().ok()?;
    let mut rows = parse_moxel_rows(&fields);
    // Keep an unmeasured list in its row until admission: returning None for
    // the cell would let the legacy row scanner silently truncate the stream.
    if rows.iter().flat_map(|row| &row.cells).any(|cell| {
        cell.value
            .iter()
            .chain(&cell.detail_value)
            .any(MoxelCellValue::has_unmeasured_value_list)
    }) {
        return None;
    }
    if rows.is_empty() {
        return None;
    }
    let (vertical_groups, horizontal_groups) = parse_moxel_row_column_groups(&fields);
    let (merges, horizontal_unmerges, vertical_unmerges) = parse_moxel_merge_regions(&fields);
    let named_items = parse_moxel_named_items(&fields);
    let areas = named_items
        .iter()
        .filter_map(|item| match item {
            MoxelNamedItem::Cells(area) => Some(area.clone()),
            MoxelNamedItem::Drawing { .. } => None,
        })
        .collect::<Vec<_>>();
    let print_area = parse_moxel_print_area(&fields);
    let (
        column_sets,
        row_column_ids,
        declared_sheet_height,
        source_column_format_order,
        has_explicit_sparse_column_set_default,
    ) = parse_moxel_column_sets_with_source_format_order(&fields);
    // A row's column-set identity is part of the payload an empty run folds on,
    // so it has to be in place before the fold. Folding first let a run swallow
    // the row that opens a new column set and drop its `<columnsID>` with it.
    for row in &mut rows {
        if let Some(columns_id) = row_column_ids.get(&row.index) {
            row.columns_id = Some(columns_id.clone());
        }
    }
    compact_moxel_empty_row_ranges(&mut rows);
    let pictures =
        parse_moxel_pictures_with_standard_names(&fields, object_refs, standard_picture_name);
    let style_refs = parse_moxel_style_refs(&fields, object_refs);
    let mut default_format = parse_moxel_default_format(&fields, object_refs);
    let print_settings = parse_moxel_print_settings(&fields);
    let empty_headers_footers = parse_moxel_empty_headers_footers(&fields);
    let header_footer_slots = parse_moxel_header_footer_slots(&fields);
    let header_footer_format_ref = parse_moxel_uniform_header_footer_format_ref(&fields);
    let drawings = parse_moxel_drawings(&fields, object_refs);
    // A cell note is a drawing record of its own -- `drawingType` `Comment`,
    // its own `<formatIndex>` -- and the format it names *can* be a drawing
    // format: of the 23 `<format>` elements that publish `<print>` across the
    // five corpora, eleven sit in documents with no `<drawing>` at all, and
    // in each the format they name is exactly a `<note>`'s `<formatIndex>`.
    // In `Reports/РасчетСтоимостиЧистыхАктивов/Templates/
    // РасчетСтоимостиЧистыхАктивов` the whole `<formatIndex>` set is
    // `{1..8, 31}`, disjoint from the `<f>` set the cells cite, and format 31
    // is the one that publishes `<print>false</print>`.
    //
    // A note's format only reads that way while nothing *else* names it.
    // 1С:УТ 11.5.27.75's `Documents/ИзменениеАссортимента/Templates/
    // ЗагрузкаИзФайла` and four documents like it share one format between a
    // note and their report header, and the platform renders it as a cell
    // format there; an earlier pass that took every note format as a drawing
    // format broke those five on ut and fourteen on uh. Excluding only the
    // formats the rows and cells name did not separate them either - the
    // shared entry is reached through a column set's own default or the
    // header/footer reference. Every other namer of the source table is
    // therefore excluded here: rows, cells, columns, both spellings of a
    // column set's default, the uniform header/footer reference and each
    // header/footer slot's own.
    let mut drawing_format_indices = drawings
        .iter()
        .map(|drawing| (drawing.format_index, MoxelFormatRefKind::Drawing))
        .collect::<MoxelFormatRefKinds>();
    // The positional split that lifts trailing drawing formats out of the
    // column half keeps naming the drawings alone: a note's format sits
    // wherever the table put it, and no observation says the split treats it
    // the way it treats a drawing's own trailing entry.
    let trailing_drawing_indices = drawing_format_indices
        .keys()
        .copied()
        .collect::<BTreeSet<_>>();
    let mut cell_format_indices = BTreeSet::new();
    for row in &rows {
        cell_format_indices.insert(row.format_index);
        for cell in &row.cells {
            cell_format_indices.insert(cell.format_index);
        }
    }
    for column_set in &column_sets {
        cell_format_indices.insert(column_set.raw_default_format_index);
        if let Some(default_format_index) = column_set.default_format_index {
            cell_format_indices.insert(default_format_index);
        }
        for column in &column_set.columns {
            cell_format_indices.insert(column.format_index);
        }
    }
    if let Some(source_format_ref) = header_footer_format_ref {
        cell_format_indices.insert(source_format_ref);
    }
    for slot in header_footer_slots.iter().flatten().flatten() {
        cell_format_indices.insert(slot.source_format_ref);
    }
    for note_format_index in rows.iter().flat_map(|row| {
        row.cells
            .iter()
            .filter_map(|cell| cell.note.as_ref().map(|note| note.format_index))
    }) {
        if note_format_index > 0 && !cell_format_indices.contains(&note_format_index) {
            // `drawing_format_indices` is read by `parse_moxel_format_table`
            // against `format_offset + 1`, the entry's own 1-based place in
            // the stored table -- which is exactly what a drawing's record
            // stores and what `parse_moxel_drawing_format_record` keeps
            // unchanged. A cell's, a row's and a note's stored reference is
            // carried one higher (`parse_moxel_note`'s `checked_add(1)`), an
            // internal offset the publishing path takes back off again
            // (`note.source_format_index - 1`). Comparing note against cell
            // above stays in that raised space, where both sides sit; the
            // set the table is read against does not.
            //
            // `Reports/РасчетСтоимостиЧистыхАктивов/Templates/
            // РасчетСтоимостиЧистыхАктивов` shows the gap: its two notes
            // store 24, its 45 stored formats put seven column entries in
            // front, so the platform publishes that entry at 31 -- and 31 is
            // the one that carries `<print>false</print>`. Marking 25
            // instead left 31 read as a cell format
            // (`<bottomBorder>1</bottomBorder>`).
            drawing_format_indices
                .entry(note_format_index - 1)
                .or_insert(MoxelFormatRefKind::Note);
        }
    }
    let zero_column_format_table_is_width_only =
        parse_moxel_format_table(&fields, 0, &style_refs, &drawing_format_indices, &[])
            .is_some_and(|formats| {
                formats.len() == 1 && formats.first().is_some_and(is_moxel_width_only_format)
            });
    let observed_column_count = rows
        .iter()
        .flat_map(|row| row.cells.iter().map(|cell| cell.column_index + 1))
        .max()
        .unwrap_or(0);
    // MOXCEL normally stores the last zero-based column index, hence the
    // usual `+ 1` above.  A structurally empty sheet is the one exception:
    // its raw value is zero even though it has no columns at all.  Treating
    // it as one implicit column manufactures an empty palette slot, shifts
    // every format reference, and materialises a height on export.
    let zero_column_width_only = raw_declared_column_count == 0
        && observed_column_count == 0
        && column_sets.is_empty()
        && rows.iter().all(is_moxel_compactable_empty_row)
        && parse_moxel_default_format_width(&fields, 0).is_some()
        && zero_column_format_table_is_width_only
        && default_format.is_empty()
        && fonts.is_empty()
        && pictures.is_empty()
        && style_refs.iter().all(Option::is_none)
        && declared_sheet_height.unwrap_or(0) == 0
        && vertical_groups.is_empty()
        && horizontal_groups.is_empty()
        && merges.is_empty()
        && horizontal_unmerges.is_empty()
        && vertical_unmerges.is_empty()
        && named_items.is_empty()
        && areas.is_empty()
        && print_area.is_none()
        && print_settings.is_none()
        && !empty_headers_footers
        && header_footer_format_ref.is_none()
        && drawings.is_empty();
    let declared_column_count = if zero_column_width_only {
        0
    } else {
        raw_declared_column_count + 1
    };
    let column_count = if observed_column_count > 0 {
        observed_column_count
    } else {
        declared_column_count
    };
    let mut column_sets = if column_sets.is_empty() {
        default_moxel_column_sets(column_count)
    } else {
        column_sets
    };
    let column_format_slots = moxel_column_format_slots(&column_sets, column_count);
    let source_column_format_refs = moxel_source_column_format_refs(&column_sets);
    let source_column_format_offset = moxel_source_column_format_offset(&column_sets);
    let has_high_source_column_format_refs = column_sets
        .iter()
        .flat_map(|column_set| column_set.columns.iter())
        .filter_map(|column| column.source_format_index)
        .any(|source_format_index| source_format_index > column_format_slots);
    let needs_sparse_column_set_default_format =
        source_column_format_offset > 0 && header_footer_format_ref.is_some();
    if source_column_format_offset == 0 && column_format_slots == 0 {
        normalize_moxel_zero_column_format_refs(&mut rows);
    }
    let mut default_format_width = parse_moxel_default_format_width(&fields, column_format_slots);
    // The leading default-format record writes a font member next to its width;
    // it is kept only while the width in force is still that record's own.
    let default_format_font = fields
        .iter()
        .take(8)
        .find_map(|field| parse_moxel_leading_default_format_record(field))
        .filter(|(width, _)| Some(*width) == default_format_width)
        .map(|(_, font)| font);
    let has_equal_width_only_format_table =
        parse_moxel_equal_width_only_format_table(&fields, column_count).is_some();
    let sparse_source_format_refs = moxel_uses_sparse_source_format_refs(
        &column_sets,
        column_count,
        &rows,
        &default_format,
        default_format_width,
    );
    let sparse_body_source_offset = if sparse_source_format_refs {
        moxel_sparse_body_source_format_offset(&rows, &source_column_format_refs)
    } else {
        0
    };
    if sparse_source_format_refs
        && has_high_source_column_format_refs
        && source_column_format_refs.len() > 1
        && default_format_width.is_some()
        && default_format.border_color.is_none()
        && default_format.is_empty()
        && style_refs.first().and_then(|slot| slot.as_deref()) == Some("style:BorderColor")
    {
        default_format.font = Some(0);
        default_format.border_color = Some("style:BorderColor".to_string());
    }

    let format_offset = if sparse_source_format_refs || has_equal_width_only_format_table {
        0
    } else {
        column_format_slots.saturating_sub(1)
    };
    for row in &mut rows {
        if source_column_format_offset == 0 {
            if row.format_index > 1 {
                row.format_index += format_offset;
            }
            for cell in &mut row.cells {
                if cell.format_index > 0 {
                    cell.format_index += format_offset;
                }
                if let Some(note) = &mut cell.note
                    && note.format_index > 0
                {
                    note.format_index += format_offset;
                }
            }
        }
    }
    // The sheet's own row count is a stored field - the scalar directly behind
    // the default column-set record - not something to be re-derived from the
    // rows, merges and named areas that happen to be present.  Evidence (native
    // 1С:УТ 11.5.27.75, all 683 MOXCEL spreadsheet templates): the declared
    // value equals the published `<height>` in 681 of them and the remaining
    // two declare 0, where the platform publishes `<vgRows>0</vgRows>` and no
    // `<height>` at all - zero counterexamples.  `<vgRows>` never disagrees
    // with `<height>`.  Re-deriving it overshoots wherever the body keeps rows
    // past the sheet's end (367 -> 1091 in
    // `Catalogs/КлассификаторУпаковкиЭПД/.../КлассификаторУпаковки`).
    let height = if zero_column_width_only {
        0
    } else if let Some(declared_sheet_height) = declared_sheet_height {
        declared_sheet_height
    } else {
        moxel_spreadsheet_height(
            &rows,
            &merges,
            &horizontal_unmerges,
            &vertical_unmerges,
            &areas,
        )
    };
    let number_format_refs = parse_moxel_number_format_refs(
        &fields,
        column_format_slots,
        &style_refs,
        &drawing_format_indices,
    );
    if default_format.is_empty()
        && default_format_width.is_none()
        && let Some(leading_default_format) =
            parse_moxel_leading_default_format(&fields, &style_refs, &number_format_refs)
    {
        default_format_width = leading_default_format.width;
        default_format = leading_default_format;
    }
    let (
        column_formats,
        formats,
        internal_sources,
        source_format_map,
        leading_source_column_formats,
    ) = parse_moxel_formats_with_source_map(
        &fields,
        column_format_slots,
        sparse_source_format_refs,
        &source_column_format_refs,
        &source_column_format_order,
        &style_refs,
        &drawing_format_indices,
        &trailing_drawing_indices,
        &number_format_refs,
    );
    // The same table the split above consumed, kept in the order the body
    // stores it: a header/footer record indexes this order, and nothing else in
    // the IR preserves it once the column formats are lifted out.
    let source_formats = parse_moxel_format_table(
        &fields,
        column_format_slots,
        &style_refs,
        &drawing_format_indices,
        &number_format_refs,
    )
    .unwrap_or_default();
    let (mut column_formats, mut formats) = (column_formats, formats);
    let source_format_map = source_format_map.filter(|source_format_map| {
        moxel_source_format_refs_are_complete(
            source_format_map,
            &column_sets,
            &rows,
            &drawings,
            header_footer_format_ref,
        )
    });
    if source_column_format_offset == 0 && column_formats.is_empty() && formats.is_empty() {
        restore_moxel_source_format_refs_without_format_table(&mut rows);
    }
    // The platform's own pool order, taken from the stored references. The walk
    // is the platform's own, so it only applies to a body that carries the
    // platform's fixed header/footer prefix: a body this writer packed stores
    // its references on a different convention and keeps its own path.
    let source_first_use_order = moxel_internal_by_source(&internal_sources)
        .filter(|_| moxel_body_has_fixed_prefix(&fields) && !column_formats.is_empty())
        .and_then(|internal_by_source| {
            moxel_first_use_source_order(
                &column_sets,
                &rows,
                &drawings,
                header_footer_slots.as_ref(),
                internal_sources.len(),
            )
            .map(|(sources, default_format_position)| {
                (internal_by_source, sources, default_format_position)
            })
        });
    let mut drawings = drawings;
    if let Some((internal_by_source, _, _)) = &source_first_use_order {
        remap_moxel_sites_to_source_slots(
            &mut column_sets,
            &mut rows,
            &mut drawings,
            internal_by_source,
        );
    } else if source_column_format_offset > 0 {
        if sparse_source_format_refs {
            if let Some(source_format_map) = &source_format_map {
                remap_moxel_column_set_source_format_indices(&mut column_sets, source_format_map);
                remap_moxel_row_and_cell_source_format_indices(&mut rows, source_format_map);
            } else {
                remap_moxel_column_set_sparse_internal_format_indices(
                    &mut column_sets,
                    &source_column_format_refs,
                    column_formats.len(),
                    formats.len(),
                );
                remap_moxel_row_and_cell_sparse_internal_format_indices(
                    &mut rows,
                    &source_column_format_refs,
                    column_formats.len(),
                    formats.len(),
                    sparse_body_source_offset,
                );
            }
        } else if column_formats.len() > source_column_format_refs.len()
            || needs_sparse_column_set_default_format
        {
            let source_output_indices = moxel_source_derived_internal_output_order(
                &column_sets,
                column_formats.len(),
                formats.len(),
            );
            remap_moxel_column_set_internal_format_indices(
                &mut column_sets,
                column_formats.len(),
                formats.len(),
            );
            remap_moxel_row_and_cell_sparse_source_format_indices(
                &mut rows,
                &source_column_format_refs,
                &source_output_indices,
            );
        } else {
            remap_moxel_column_set_output_format_indices(
                &mut column_sets,
                &source_column_format_refs,
            );
            remap_moxel_row_and_cell_output_format_indices(&mut rows, &source_column_format_refs);
        }
    } else if leading_source_column_formats {
        remap_moxel_leading_source_column_format_indices(&mut rows);
    } else if sparse_source_format_refs && !source_column_format_refs.is_empty() {
        remap_moxel_column_set_output_format_indices(&mut column_sets, &source_column_format_refs);
        remap_moxel_row_and_cell_output_format_indices(&mut rows, &source_column_format_refs);
    }
    let extra_formats = BTreeMap::new();
    let header_footer_format_index = if let Some((internal_by_source, _, _)) =
        &source_first_use_order
    {
        header_footer_format_ref
            .and_then(|source_format_index| internal_by_source.get(source_format_index).copied())
            .filter(|internal| *internal > 0)
    } else if needs_sparse_column_set_default_format {
        resolve_sparse_moxel_column_set_default_format_index(
            &mut column_sets,
            column_formats.len(),
            &formats,
            header_footer_format_ref,
            source_format_map.as_ref(),
            has_explicit_sparse_column_set_default,
        )
    } else {
        None
    };
    let all_formats = column_formats
        .iter()
        .chain(formats.iter())
        .cloned()
        .collect::<Vec<_>>();
    let mut fonts = fonts;
    normalize_moxel_fonts(&mut fonts, &all_formats);
    let has_sparse_column_sets = column_sets
        .iter()
        .any(|column_set| column_set.columns.len() != column_set.size);
    // The leading default-format record is read here, ahead of the line table,
    // because it is a published format: `moxel_format_for_index` renders the
    // slot `<defaultFormatIndex>` materializes from it, so the lines it cites
    // are lines the document publishes and the table must keep them. Reading it
    // only after the table was compacted left
    // `Documents/ОперацияМеждународный/Templates/
    // МакетЗагрузкиПроводокБезКорреспонденции` -- whose 22 stored formats cite
    // no line at all and whose leading record cites line 0 through its
    // `border` member -- publishing no `<line>` against native's one.
    let mut leading_default_format = fields
        .get(MOXEL_LEADING_DEFAULT_FORMAT_FIELD)
        .and_then(|field| parse_moxel_format(field, &style_refs, &number_format_refs));
    // The document's own line table is authoritative wherever it decodes; the
    // legacy reconstruction below only runs when the slot refuses.
    let mut stored_lines = parse_moxel_line_table(&fields);
    // CovObservedSheetDrawingBorder has one drawing line and a cell border
    // referring to the next slot. Native export publishes that missing slot
    // as an unstyled line. Importing that XML stores the nil descriptor.
    if let Some(lines) = &mut stored_lines
        && let [only] = lines.as_slice()
        && only.line_type == "v8ui:SpreadsheetDocumentDrawingLineType"
        && all_formats
            .iter()
            .chain(leading_default_format.iter())
            .any(|format| format.left_border == Some(1))
    {
        lines.push(MoxelLine::UNSTYLED);
    }
    let resolved_lines = match stored_lines
        .filter(|lines| moxel_line_table_covers_references(lines, &all_formats))
    {
        Some(lines) => {
            let line_scan_formats = all_formats
                .iter()
                .cloned()
                .chain(std::iter::once(default_format.clone()))
                .chain(
                    leading_default_format
                        .iter()
                        .filter(|format| !format.is_empty())
                        .cloned(),
                )
                .collect::<Vec<_>>();
            let (lines, line_remap) = compact_moxel_line_table(lines, &line_scan_formats);
            let all_formats = if let Some(line_remap) = &line_remap {
                for format in column_formats.iter_mut().chain(formats.iter_mut()) {
                    remap_moxel_format_line_refs(format, line_remap);
                }
                remap_moxel_format_line_refs(&mut default_format, line_remap);
                if let Some(leading) = leading_default_format.as_mut() {
                    remap_moxel_format_line_refs(leading, line_remap);
                }
                column_formats
                    .iter()
                    .chain(formats.iter())
                    .cloned()
                    .collect::<Vec<_>>()
            } else {
                all_formats
            };
            let lines = finalize_moxel_line_slots(
                lines
                    .into_iter()
                    .map(|line| ResolvedMoxelLine {
                        line,
                        raw_parents: Vec::new(),
                        transformations: Vec::new(),
                        format_support: Vec::new(),
                        ambiguous: false,
                        fail_closed: false,
                    })
                    .collect(),
                &all_formats,
            );
            normalize_moxel_report_header_tail_back_color(
                &column_sets,
                &column_formats,
                &lines,
                &mut formats,
            );
            lines
        }
        None => {
            let spanned_fields = moxel_root_field_spans(body, &fields);
            let mut lines = parse_moxel_lines_with_raw_spans(
                &fields,
                &spanned_fields,
                &all_formats,
                has_sparse_column_sets,
            );
            normalize_moxel_single_set_report_header_tail(
                &column_sets,
                &column_formats,
                &mut lines,
                &mut formats,
            );
            lines
        }
    };
    // XML keeps consuming the same projected palette as before.  The optional
    // sink sees exactly this final carried state, before it is projected away.
    trace_final_moxel_lines(&resolved_lines, trace_sink);
    let lines = resolved_lines
        .into_iter()
        .map(|resolved| resolved.line)
        .collect::<Vec<_>>();
    let drawing_max_format_index = drawings
        .iter()
        .map(|drawing| drawing.format_index)
        .max()
        .unwrap_or(0);
    // The highest slot any record actually names. The floor this used to carry
    // named slot 1 even where no column, row, cell, note or drawing names
    // anything, which pushed the materialized default format one slot along and
    // left the slot it skipped in the pool as an unreferenced `<format/>`.
    let row_cell_max_format_index = rows.iter().fold(
        moxel_column_format_slots(&column_sets, column_count),
        |max_index, row| {
            let row_max = row.cells.iter().fold(row.format_index, |cell_max, cell| {
                cell_max.max(cell.format_index).max(
                    cell.note
                        .as_ref()
                        .map(|note| note.format_index)
                        .unwrap_or(0),
                )
            });
            max_index.max(row_max)
        },
    );
    let max_format_index = row_cell_max_format_index.max(drawing_max_format_index);
    let format_table_fallback = column_formats.len() + formats.len() + 1;
    let mut default_format_index = moxel_default_format_index(
        &column_sets,
        print_settings.as_ref(),
        !default_format.is_empty() || default_format_width.is_some(),
        format_table_fallback.max(max_format_index + 1),
    );
    // The leading record is what `<defaultFormatIndex>` names, so a table entry
    // that already carries its bytes is the slot: the pool must not grow a copy
    // of it beside the original. (It is read further up, before the line table,
    // because the lines it cites are published lines.)
    if default_format_index.is_some_and(|index| index > column_formats.len() + formats.len())
        && let Some(leading) = leading_default_format
            .as_ref()
            .filter(|format| !format.is_empty())
        && let Some(existing) = column_formats
            .iter()
            .chain(formats.iter())
            .position(|format| format == leading)
    {
        default_format_index = Some(existing + 1);
    }
    if default_format_index.is_some_and(|index| index > column_formats.len() + formats.len())
        && let Some((existing_index, exact_font_zero_match)) =
            resolve_existing_moxel_default_format_index(
                &column_formats,
                &formats,
                &default_format,
                default_format_width,
            )
    {
        default_format_index = Some(existing_index);
        if exact_font_zero_match && default_format.is_empty() {
            default_format.font = Some(0);
        }
    }
    if header_footer_format_index.is_some()
        && default_format.is_empty()
        && default_format_width.is_none()
    {
        default_format_index = None;
    }
    if column_sets.len() == 1
        && let Some(shared_format_index) = header_footer_format_index
        && shared_format_index > column_formats.len()
        && let Some(shared_format) =
            moxel_internal_format(&column_formats, &formats, shared_format_index)
    {
        if shared_format.is_empty() {
            if default_format_index.is_none_or(|index| index <= column_formats.len()) {
                default_format_index = Some(shared_format_index);
            }
        } else {
            default_format_index = None;
        }
    }
    if column_sets.len() == 1
        && let Some(shared_format_index) = header_footer_format_index
        && shared_format_index > column_formats.len()
        && let Some(shared_format) =
            moxel_internal_format(&column_formats, &formats, shared_format_index)
        && shared_format.is_empty()
        && default_format_index.is_some_and(|index| index > shared_format_index)
        && let Some(default_set) = column_sets.first_mut()
    {
        default_set.default_format_index = Some(shared_format_index);
    }
    // The document's own default format takes its position in the same walk,
    // between the drawings and the header/footer records. Where it materializes
    // a slot of its own the pool grows by exactly that one entry; where the
    // table already carries it the walk is the table's own length.
    let first_use_pool = source_first_use_order.and_then(
        |(internal_by_source, sources, default_format_position)| {
            let mut ordered = sources
                .iter()
                .map(|source_format_index| {
                    internal_by_source
                        .get(*source_format_index)
                        .copied()
                        .unwrap_or(0)
                })
                .collect::<Vec<_>>();
            if ordered.contains(&0) {
                return None;
            }
            match default_format_index {
                Some(index) if index > ordered.len() => {
                    if index != ordered.len() + 1 {
                        return None;
                    }
                    ordered.insert(default_format_position, index);
                }
                // A leading default format the table does not already carry is
                // materialized by the renderer, which appends it; that is only
                // the platform's position when nothing follows the walk.
                None if default_format_position < ordered.len()
                    && leading_default_format
                        .as_ref()
                        .is_some_and(|leading| !leading.is_empty())
                    && !column_formats
                        .iter()
                        .chain(formats.iter())
                        .any(|format| Some(format) == leading_default_format.as_ref()) =>
                {
                    return None;
                }
                _ => {}
            }
            Some(ordered)
        },
    );
    let mut spreadsheet = MoxelSpreadsheet {
        column_count,
        column_sets,
        column_formats,
        extra_formats,
        default_format_width,
        default_format_font,
        default_format,
        formats,
        source_formats,
        rows,
        vertical_groups,
        horizontal_groups,
        merges,
        horizontal_unmerges,
        vertical_unmerges,
        page_breaks: parse_moxel_page_breaks(&fields),
        named_items,
        areas,
        internal_sources,
        first_use_pool,
        print_area,
        repeat_rows: parse_moxel_repeat_rows(&fields),
        group_header_colors: parse_moxel_group_header_colors(&fields, &style_refs),
        print_settings,
        lines,
        unresolved_font_styles: (!fonts.is_empty() || unresolved_font_styles != 0)
            .then_some(unresolved_font_styles),
        fonts,
        drawings,
        pictures,
        header_footer_format_index,
        header_footer_slots,
        default_format_index,
        language_settings: fields
            .get(3)
            .and_then(|field| parse_moxel_language_settings(field)),
        template_mode: !moxel_body_has_fixed_prefix(&fields)
            || fields.get(13).map(|field| field.trim()) != Some("0"),
        step_direction: moxel_body_has_fixed_prefix(&fields)
            .then(|| moxel_step_direction_xml(fields.get(14).map(|field| field.trim())))
            .flatten(),
        leading_default_format,
        source_format_map,
        height,
        value_types: parse_moxel_value_types(&fields, generated_types, builtin_type_reference),
        control_types: parse_moxel_control_types(&fields),
        mask_refs: parse_moxel_mask_refs(&fields),
        base_sheet: None,
        extension_method: None,
    };
    if sparse_source_format_refs
        && let Some(source_font_map) =
            MoxelSourceFontMap::try_new(&spreadsheet, sparse_body_source_offset, has_masked_scale)
    {
        remap_moxel_source_fonts(&source_font_map, &mut spreadsheet);
    }
    normalize_moxel_lines_to_published_citation_order(&mut spreadsheet);
    restore_moxel_text_of_cells_whose_format_states_no_parameter(&mut spreadsheet);
    if let Some(palette) = palette {
        *palette = Some(parse_moxel_raw_palette_provenance(&fields, object_refs));
    }
    Some(spreadsheet)
}

/// A cell's text container is published as `<parameter>` only where the cell's
/// own format states `fillType` `Parameter`; every other cell publishes the
/// same container as a text list.
///
/// The container cannot answer this by itself. `{1,1,{"",<content>}}` -- a sole
/// item with an empty language -- is what both a parameter reference and a
/// one-item text list store, so the leading-empty-language test the cell reader
/// applies is a guess wherever a document spells a text list that way. The
/// format the cell names does answer it, and the whole stand agrees:
///
/// Evidence (all eight native corpora -- ERP УХ 3.2.12.6, 1С:УТ 11.5.27.75,
/// Документооборот КОРП 3.0.21.3, БСП demo and base, WMS5 Модуль Web-обмена,
/// ERP УХ Web_Service and MDM_Management -- every spreadsheet document in every
/// published XML, 18 715 661 cells): all 94 332 cells that publish
/// `<parameter>` name a format whose published body carries
/// `<fillType>Parameter</fillType>`, and not one cell behind such a format
/// publishes `<tl>`/`<tfl>` instead. In the other direction only three cells in
/// the entire stand publish a text list whose leading item has an empty
/// language -- two in ERP УХ's `Catalogs/СоответствиеВнешнимИБ/Templates/
/// МакетОтображения` (formats stating `Text` and stating no `fillType`) and one
/// in `DataProcessors/ДокументооборотСКонтролирующимиОрганами/Templates/
/// АктСверкиСФНС5_03` -- and those three are exactly the cells the guess spells
/// as parameters.
///
/// The pass reads the format through `moxel_format_for_index`, which is the
/// same call the published pool entry is rendered from, so the `fillType` it
/// tests is the one the document itself publishes for that slot. A cell whose
/// format slot is 0 names no format at all and therefore states no
/// `fillType`; the stand publishes no `<parameter>` behind such a cell.
fn restore_moxel_text_of_cells_whose_format_states_no_parameter(
    spreadsheet: &mut MoxelSpreadsheet,
) {
    let cited = spreadsheet
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .filter(|cell| cell.parameter.is_some())
        .map(|cell| cell.format_index)
        .collect::<BTreeSet<_>>();
    if cited.is_empty() {
        return;
    }
    let parameter_formats = cited
        .into_iter()
        .filter(|format_index| {
            *format_index > 0
                && moxel_format_for_index(spreadsheet, *format_index).fill_type == Some("Parameter")
        })
        .collect::<BTreeSet<_>>();
    for cell in spreadsheet
        .rows
        .iter_mut()
        .flat_map(|row| row.cells.iter_mut())
    {
        if cell.parameter.is_none() {
            continue;
        }
        if parameter_formats.contains(&cell.format_index) {
            // The format names a parameter: the container is the reference the
            // cell publishes, and no text list is published beside it.
            cell.text = Vec::new();
            continue;
        }
        cell.parameter = None;
        // An item whose content is empty is not published as content; the
        // container is the self-closed element instead, exactly as the text
        // branch of the reader above spells it.
        cell.text.retain(|item| !item.content.is_empty());
        cell.empty_text = cell.text.is_empty();
    }
}

/// The line references one published `<format>` element names, in the order the
/// element writes them.
///
/// `push_moxel_format_body_xml` writes `drawingBorder` ahead of `border`, and
/// writes the four side references only where `border` is absent - a stored
/// side reference behind a `border` is never published at all. Reading the
/// stored members in their struct order instead would cite a line the document
/// does not cite.
fn moxel_published_line_citations(format: &MoxelFormat) -> Vec<usize> {
    if format.is_empty() {
        return Vec::new();
    }
    let mut cited = Vec::new();
    if let Some(index) = format.drawing_border {
        cited.push(index);
    }
    if let Some(index) = format.border {
        cited.push(index);
        return cited;
    }
    for index in [
        format.left_border,
        format.top_border,
        format.right_border,
        format.bottom_border,
    ]
    .into_iter()
    .flatten()
    {
        cited.push(index);
    }
    cited
}

/// The published `<line>` table is exactly the entries the published `<format>`
/// pool cites, in first-citation order.
///
/// Evidence (every `Templates/*/Ext/Template.xml` of ERP УХ 3.2.12.6,
/// 1С:УТ 11.5.27.75, Документооборот КОРП 3.0.21.3 and БСП demo/base that
/// publishes a line table - 12 414 documents): walking the published `<format>`
/// elements in document order and reading their `border`/`leftBorder`/
/// `topBorder`/`rightBorder`/`bottomBorder`/`drawingBorder` references in
/// publication order, the first mention of each new index is always exactly one
/// past the previous one, and the number of distinct mentioned indexes always
/// equals the number of `<line>` elements. Zero counterexamples.
///
/// `compact_moxel_line_table` runs before the pool exists and can only walk the
/// internal `column_formats ++ formats ++ default_format` concatenation, which
/// is not the published order wherever `moxel_output_format_indices` reorders
/// the pool - nor the published member order. This pass runs once the pool is
/// known and is a no-op on any document whose table already satisfies the fact
/// above, so it can only move a document the walk disagrees with.
fn normalize_moxel_lines_to_published_citation_order(spreadsheet: &mut MoxelSpreadsheet) {
    if spreadsheet.lines.is_empty() {
        return;
    }
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    for format_index in moxel_output_format_indices(spreadsheet) {
        for index in
            moxel_published_line_citations(&moxel_format_for_index(spreadsheet, format_index))
        {
            if seen.insert(index) {
                order.push(index);
            }
        }
    }
    // This pass decides order, never membership: which entries survive is
    // `compact_moxel_line_table`'s call, made against its own coverage
    // evidence. A walk that does not name every entry of the table it was
    // handed - or names one the table cannot answer - is therefore not this
    // pass's case and leaves the table exactly as it found it.
    if order.len() != spreadsheet.lines.len()
        || order.iter().any(|index| *index >= spreadsheet.lines.len())
    {
        return;
    }
    if order.iter().copied().eq(0..spreadsheet.lines.len()) {
        return;
    }
    let remap = order
        .iter()
        .enumerate()
        .map(|(published, stored)| (*stored, published))
        .collect::<BTreeMap<_, _>>();
    let lines = order
        .iter()
        .map(|stored| spreadsheet.lines[*stored].clone())
        .collect::<Vec<_>>();
    for format in spreadsheet
        .column_formats
        .iter_mut()
        .chain(spreadsheet.formats.iter_mut())
    {
        remap_moxel_format_line_refs(format, &remap);
    }
    remap_moxel_format_line_refs(&mut spreadsheet.default_format, &remap);
    spreadsheet.lines = lines;
}

pub fn normalize_moxel_fonts(fonts: &mut Vec<MoxelFont>, formats: &[MoxelFormat]) {
    let Some(max_used_index) = formats.iter().filter_map(|format| format.font).max() else {
        return;
    };
    if max_used_index != fonts.len() || fonts.is_empty() {
        return;
    }
    if fonts.iter().any(|font| font.kind == "StyleItem") {
        return;
    }
    if !fonts
        .last()
        .is_some_and(|font| font.kind == "Absolute" && font.ref_name.is_none())
    {
        return;
    }

    // Some MXL variants reference one implicit TextFont slot that is not present
    // in the raw font table. Native XML places it before the last explicit font.
    fonts.insert(
        fonts.len() - 1,
        MoxelFont {
            ref_name: Some("style:TextFont".to_string()),
            face_name: None,
            height: None,
            bold: None,
            italic: None,
            underline: None,
            strikeout: None,
            kind: "StyleItem",
            scale: None,
        },
    );
}

pub fn default_moxel_column_sets(column_count: usize) -> Vec<MoxelColumnSet> {
    vec![MoxelColumnSet {
        id: None,
        default_format_index: None,
        raw_default_format_index: 0,
        size: column_count,
        columns: (0..column_count)
            .map(|index| MoxelColumn {
                index: index as i32,
                format_index: index + 1,
                source_format_index: None,
            })
            .collect(),
    }]
}

#[doc(hidden)]
pub fn parse_moxel_column_sets(
    fields: &[&str],
) -> (Vec<MoxelColumnSet>, BTreeMap<usize, String>, Option<usize>) {
    let (column_sets, row_column_ids, declared_sheet_height, _, _) =
        parse_moxel_column_sets_with_source_format_order(fields);
    (column_sets, row_column_ids, declared_sheet_height)
}

/// What [`parse_moxel_column_sets_with_source_format_order`] reads, in the
/// order `parse_moxel_spreadsheet_text_with_depth` binds it:
/// `column_sets`, `row_column_ids`, `declared_sheet_height`,
/// `source_column_format_order` and `has_explicit_sparse_column_set_default`.
type MoxelColumnSetsWithSourceFormatOrder = (
    Vec<MoxelColumnSet>,
    BTreeMap<usize, String>,
    Option<usize>,
    Vec<usize>,
    bool,
);

fn parse_moxel_column_sets_with_source_format_order(
    fields: &[&str],
) -> MoxelColumnSetsWithSourceFormatOrder {
    let shapes = root_shapes(fields);
    for index in 0..fields.len() {
        // `{count, default, uuid, n, (index, format) * n}`, `n <= 2048`.
        if !root_shape_allows(shapes.as_deref(), index, |shape| {
            shape.braced()
                && shape.len >= 4
                && (shape.len - 4) % 2 == 0
                && (shape.len - 4) / 2 <= 2048
                && shape.head_usize().is_ok()
        }) {
            continue;
        }
        // The third member is the set's uuid, never a list or a string.
        if matches!(braced_field_first_byte(fields[index], 2), Some(b'{' | b'"')) {
            continue;
        }
        let Some(default_set) = parse_moxel_column_set(fields[index]) else {
            continue;
        };
        let Some(default_source_format_index) =
            parse_moxel_column_set_raw_default_format_index(fields[index])
        else {
            continue;
        };
        if default_set.id.is_some() || index + 2 >= fields.len() {
            continue;
        }
        let Some(declared_sheet_height) = fields
            .get(index + 1)
            .and_then(|field| field.trim().parse::<usize>().ok())
        else {
            continue;
        };
        let Some(additional_count) = fields
            .get(index + 2)
            .and_then(|field| field.trim().parse::<usize>().ok())
        else {
            continue;
        };
        // The declared count's only bound is the body's own length: the
        // additional sets have to fit behind it. The flat 64 this used to
        // carry sat below real documents and cost them their whole column
        // table -- ERP УХ 3.2.12.6 declares 66 additional sets in
        // `Reports/РегламентированныйОтчетАкцизыПриложение7/Templates/
        // ФормаОтчета2005Кв1_Раздел2`, 74 in
        // `Reports/РегламентированныйОтчетСтатистикаФорма30/Templates/
        // ФормаОтчета2019Кв1_Раздел6`, 74 in
        // `Reports/ОценкаРискаНалоговойПроверки/Templates/ПечатнаяФорма`, 76
        // in `.../ФормаОтчета2019Кв1_Раздел3` and 119 in
        // `Reports/ОценкаРискаНалоговойПроверки/Templates/МакетОтчета`. With
        // the table refused each of the five fell back to a synthetic default
        // set, whose `<size>` is the sheet's column count rather than the
        // set's own declared one.
        let Some(last) = index
            .checked_add(3)
            .and_then(|start| start.checked_add(additional_count))
        else {
            continue;
        };
        if last >= fields.len() {
            continue;
        }

        let mut column_sets = vec![default_set];
        let mut raw_default_format_indices = vec![default_source_format_index];
        let mut cursor = index + 3;
        for _ in 0..additional_count {
            let Some(column_set) = parse_moxel_column_set(fields[cursor]) else {
                column_sets.clear();
                break;
            };
            let Some(raw_default_format_index) =
                parse_moxel_column_set_raw_default_format_index(fields[cursor])
            else {
                column_sets.clear();
                break;
            };
            if column_set.id.is_none() {
                column_sets.clear();
                break;
            }
            column_sets.push(column_set);
            raw_default_format_indices.push(raw_default_format_index);
            cursor += 1;
        }
        if column_sets.is_empty() || column_sets.len() != raw_default_format_indices.len() {
            continue;
        }
        normalize_moxel_column_set_format_indices(&mut column_sets);
        let row_column_ids =
            parse_moxel_row_column_set_ids(fields, cursor, &column_sets[1..]).unwrap_or_default();
        let source_format_order =
            moxel_source_column_format_refs_in_set_order(&column_sets, &raw_default_format_indices);
        let has_explicit_sparse_column_set_default = raw_default_format_indices
            .iter()
            .skip(1)
            .any(|format_index| *format_index == 1);
        return (
            column_sets,
            row_column_ids,
            Some(declared_sheet_height),
            source_format_order,
            has_explicit_sparse_column_set_default,
        );
    }
    (Vec::new(), BTreeMap::new(), None, Vec::new(), false)
}

fn parse_moxel_column_set_raw_default_format_index(text: &str) -> Option<usize> {
    let fields = split_1c_braced_fields(text, 0)?;
    fields.get(1)?.trim().parse::<usize>().ok()
}

fn moxel_source_column_format_refs_in_set_order(
    column_sets: &[MoxelColumnSet],
    raw_default_format_indices: &[usize],
) -> Vec<usize> {
    if column_sets.len() != raw_default_format_indices.len() {
        return Vec::new();
    }
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::new();
    for (column_set, raw_default_format_index) in column_sets.iter().zip(raw_default_format_indices)
    {
        if *raw_default_format_index > 0 && seen.insert(*raw_default_format_index) {
            ordered.push(*raw_default_format_index);
        }
        for source_format_index in column_set
            .columns
            .iter()
            .filter_map(|column| column.source_format_index)
        {
            if source_format_index > 0 && seen.insert(source_format_index) {
                ordered.push(source_format_index);
            }
        }
    }
    ordered
}

/// One count-prefixed group run: `{count, (record, -1) * count}`.
///
/// Returns the decoded records and the index just past the run. The count is
/// the record's own declared one; the only bound on it is the one the field
/// list itself proves, since every record costs two fields.
fn parse_moxel_group_run(
    fields: &[&str],
    count_index: usize,
) -> Option<(Vec<MoxelVerticalGroup>, usize)> {
    let count = fields.get(count_index)?.trim().parse::<usize>().ok()?;
    let run_end = count_index
        .checked_add(count.checked_mul(2)?)?
        .checked_add(1)?;
    if run_end > fields.len() {
        return None;
    }
    let mut groups = Vec::new();
    let mut cursor = count_index + 1;
    for _ in 0..count {
        groups.push(parse_moxel_vertical_group(fields.get(cursor)?)?);
        if fields.get(cursor + 1)?.trim() != "-1" {
            return None;
        }
        cursor += 2;
    }
    Some((groups, cursor))
}

/// What `parse_moxel_group_run` can make of the run counted at `index`, told
/// by the shapes alone.
enum MoxelGroupRunShape {
    /// No run.
    None,
    /// The empty run.
    Empty,
    /// Only reading it can tell.
    Maybe,
}

fn moxel_group_run_shape(shapes: &[RootFieldShape], index: usize) -> MoxelGroupRunShape {
    let Some(shape) = shapes.get(index) else {
        return MoxelGroupRunShape::None;
    };
    match shape.scalar_usize() {
        Err(()) => MoxelGroupRunShape::None,
        Ok(None) => MoxelGroupRunShape::Maybe,
        Ok(Some(0)) => MoxelGroupRunShape::Empty,
        // The first record is a six-field group.
        Ok(Some(_)) => {
            if shapes.get(index + 1).is_some_and(|record| record.len == 6) {
                MoxelGroupRunShape::Maybe
            } else {
                MoxelGroupRunShape::None
            }
        }
    }
}

/// The document's row and column grouping block.
///
/// Shape: `{rowCount, (row group, -1) * rowCount, columnCount,
/// (column group, -1) * columnCount, 0, 0}`, published as the `<vg>` run
/// followed by the `<hg>` run.
///
/// The column run is what the previous reading missed: it demanded the three
/// literals `0, 0, 0` right behind the row run, which is exactly what the
/// block looks like when the column count is zero -- true of every document
/// on the stand but two.
/// `Reports/ИсполнениеКонтрактовГОЗ/Templates/ИсполнениеКонтрактов`
/// (ERP УХ 3.2.12.6) stores seven row groups followed by `1` and one column
/// group, and `Catalogs/НастройкиДоступностиПоСостоянию/Templates/
/// НастройкиПолейКомандДокументПредприятия` (Документооборот КОРП 3.0.21.3)
/// stores no row group at all followed by `2` and two column groups. Both
/// published their whole grouping block as nothing, because the literal
/// behind the row run was a column count rather than `0`.
///
/// The other half of the loss was a flat `count > 2048` cap on the row run:
/// ERP УХ's three
/// `Reports/РегламентированныйОтчетСтатистикаФорма85К/Templates/СхемаВыгрузкиXML*`
/// declare **2 289** row groups each and lost all of them. Nothing in the
/// format caps a document's group count; the run's own arithmetic
/// (`count * 2 + 1` fields) is the only bound the record proves, and it is
/// the one this reader now uses.
pub fn parse_moxel_row_column_groups(
    fields: &[&str],
) -> (Vec<MoxelVerticalGroup>, Vec<MoxelVerticalGroup>) {
    // A document whose row count is non-zero carries its own decoy: the `0`
    // that sits right in front of that count reads as an empty row run
    // followed by the real run taken as the column one, and it comes first.
    // The row run is therefore looked for on its own terms before the
    // rowless shape is considered at all -- which is exactly the order the
    // previous reading enforced by refusing a zero count outright.
    scan_moxel_row_column_groups(fields, true)
        .or_else(|| scan_moxel_row_column_groups(fields, false))
        .unwrap_or_default()
}

fn scan_moxel_row_column_groups(
    fields: &[&str],
    require_vertical: bool,
) -> Option<(Vec<MoxelVerticalGroup>, Vec<MoxelVerticalGroup>)> {
    let shapes = root_shapes(fields);
    for index in 0..fields.len() {
        if let Some(shapes) = shapes.as_deref() {
            match moxel_group_run_shape(&shapes.shapes, index) {
                MoxelGroupRunShape::None => continue,
                MoxelGroupRunShape::Empty if require_vertical => continue,
                // An empty row run needs a column run behind it.
                MoxelGroupRunShape::Empty => {
                    if matches!(
                        moxel_group_run_shape(&shapes.shapes, index + 1),
                        MoxelGroupRunShape::None | MoxelGroupRunShape::Empty
                    ) {
                        continue;
                    }
                }
                MoxelGroupRunShape::Maybe => {}
            }
        }
        let Some((vertical, cursor)) = parse_moxel_group_run(fields, index) else {
            continue;
        };
        if require_vertical && vertical.is_empty() {
            continue;
        }
        let Some((horizontal, cursor)) = parse_moxel_group_run(fields, cursor) else {
            continue;
        };
        if vertical.is_empty() && horizontal.is_empty() {
            continue;
        }
        if fields.get(cursor).map(|field| field.trim()) == Some("0")
            && fields.get(cursor + 1).map(|field| field.trim()) == Some("0")
        {
            return Some((vertical, horizontal));
        }
    }
    None
}

pub fn parse_moxel_vertical_group(text: &str) -> Option<MoxelVerticalGroup> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 6 {
        return None;
    }
    // Evidence (native ERP УХ 3.2.12.6): member 3 is not the fixed marker
    // `{1,0}` the previous reading demanded -- it is a localized-value list,
    // exactly the same `{1,count,{lang,content},...}` shape used everywhere
    // else in this file, whose empty (`count == 0`) form happens to render
    // as `{1,0}`. Non-empty, it carries the group's own label, published as
    // `<t>`, e.g. `{1,1,{"#","ГО"}}` for `Documents/
    // ЭлектроннаяТранспортнаяНакладная/Templates/
    // СоответствиеИменРеквизитов`'s first group (begin 0, end 813): the
    // corpus's own convention here spells the pseudo-language `#`, never
    // `ru`/`en`. Requiring the literal empty marker rejected every group in
    // any document where even one group carried a label -- the whole
    // `<vg>`/`<vgLevels>` construction, not just the labelled groups.
    let text_items = parse_moxel_localized_values(fields.get(3)?)?;
    let group_begin = match fields.get(5)?.trim() {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    Some(MoxelVerticalGroup {
        begin_row: fields.first()?.trim().parse::<usize>().ok()?,
        end_row: fields.get(1)?.trim().parse::<usize>().ok()?,
        level: fields.get(2)?.trim().parse::<usize>().ok()?,
        open: fields.get(4)?.trim().parse::<usize>().ok()? == 0,
        text: text_items,
        group_begin,
    })
}

pub fn parse_moxel_column_set(text: &str) -> Option<MoxelColumnSet> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() < 4 {
        return None;
    }
    let declared_count = fields.first()?.trim().parse::<usize>().ok()?;
    let raw_default_format_index = fields.get(1)?.trim().parse::<usize>().ok()?;
    let count = fields.get(3)?.trim().parse::<usize>().ok()?;
    if count > 2048 || fields.len() != count * 2 + 4 {
        return None;
    }
    let uuid = parse_uuid_field(fields.get(2)?.trim())?;
    let id = if uuid == "00000000-0000-0000-0000-000000000000" {
        None
    } else {
        Some(uuid)
    };
    let mut columns = Vec::with_capacity(count);
    for column_index in 0..count {
        let index = fields
            .get(column_index * 2 + 4)?
            .trim()
            .parse::<i32>()
            .ok()?;
        let format_index = fields
            .get(column_index * 2 + 5)?
            .trim()
            .parse::<usize>()
            .ok()?;
        columns.push(MoxelColumn {
            index,
            format_index,
            source_format_index: Some(format_index),
        });
    }
    Some(MoxelColumnSet {
        id,
        default_format_index: None,
        raw_default_format_index,
        size: declared_count,
        columns,
    })
}

pub fn normalize_moxel_column_set_format_indices(column_sets: &mut [MoxelColumnSet]) {
    let mut normalized = BTreeMap::new();
    for column_set in column_sets.iter_mut() {
        for column in column_set.columns.iter_mut() {
            let source_format_index = column.source_format_index.unwrap_or(column.format_index);
            if source_format_index == 0 {
                column.format_index = 0;
                continue;
            }
            let next_index = normalized.len() + 1;
            column.format_index = *normalized.entry(source_format_index).or_insert(next_index);
        }
    }
}

/// First top-level field of the header/footer block.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 spreadsheet documents): fields
/// 7 through 12 of the document's top-level list are a run of six brace groups
/// in every single document, and every one of them decodes as a header/footer
/// record. That makes the block an anchor rather than something to search for:
/// the two window scans this replaces returned the same verdict as this anchor
/// on all 683 documents, so nothing that depended on them moves.
const MOXEL_HEADER_FOOTER_BLOCK_START: usize = 7;
/// Largest forward jump in a row's own index the anchored row scan accepts
/// as a run of skipped default-format empty rows. `1_000_000` mirrors the
/// existing MOXCEL column-count ceiling used elsewhere in this reader as a
/// generic sanity bound, not an observed corpus maximum.
const MAX_MOXEL_ROW_GAP: usize = 1_000_000;

/// Block slot -> publication slot, where publication order is `leftHeader`,
/// `centerHeader`, `rightHeader`, `leftFooter`, `centerFooter`, `rightFooter`.
///
/// The block interleaves the two families: slot 0 is the left header, slot 1
/// the left footer, and so on. The left pair is pinned by the 24 documents that
/// publish only slots 0 and 1 (`leftHeader` and `leftFooter`, never a centre or
/// right element), and the header/footer parity of the remaining slots is pinned
/// by the 10 documents whose header records differ from their footer records.
/// The centre/right distinction itself is not observable in this corpus - every
/// document that publishes those four slots carries four equal records - so the
/// natural left-to-right reading is used.
const MOXEL_HEADER_FOOTER_PUBLICATION_ORDER: [usize; 6] = [0, 3, 1, 4, 2, 5];

/// Element names in publication order.
const MOXEL_HEADER_FOOTER_TAGS: [&str; 6] = [
    "leftHeader",
    "centerHeader",
    "rightHeader",
    "leftFooter",
    "centerFooter",
    "rightFooter",
];

/// Whether the body still has its fixed leading block, which is what makes the
/// scalars around it readable by position at all.
///
/// The six header/footer records occupy slots 7..=12 of every native body -
/// all 674 distinct bodies behind the 683 standalone templates and all five
/// behind the embedded blocks. This project's own packer writes a looser
/// layout that puts row data there, so a repacked body must keep the element
/// the writer used to emit unconditionally rather than read a row scalar as
/// the template-mode flag.
/// The `<stepDirection>` a body's fifteenth top-level field states.
///
/// `None` covers both the code that publishes nothing (`2`) and any code this
/// reader cannot name; see [`MoxelSpreadsheet::step_direction`] for the
/// perepis behind the two the stand separates.
fn moxel_step_direction_xml(field: Option<&str>) -> Option<&'static str> {
    match field? {
        "3" => Some("WithoutMove"),
        _ => None,
    }
}

pub fn moxel_body_has_fixed_prefix(fields: &[&str]) -> bool {
    fields
        .get(MOXEL_HEADER_FOOTER_BLOCK_START..MOXEL_HEADER_FOOTER_BLOCK_START + 6)
        .is_some_and(|block| {
            block
                .iter()
                .all(|field| parse_moxel_header_footer_record(field).is_some())
        })
}

/// The six header/footer records, in publication order.
///
/// A slot is `None` exactly when its record is `{0,0}`, which is also exactly
/// when the platform omits the element: over all 683 spreadsheet documents the
/// predicate and the published set agree in every one of the 4098 slots.
/// `None` for the whole block means either the block decoded as six empty
/// records or a record refused; either way nothing is published, which is what
/// the platform does for the 596 documents that carry no header or footer.
pub fn parse_moxel_header_footer_slots(fields: &[&str]) -> Option<Vec<Option<MoxelHeaderFooter>>> {
    let block = fields.get(MOXEL_HEADER_FOOTER_BLOCK_START..MOXEL_HEADER_FOOTER_BLOCK_START + 6)?;
    let mut slots = vec![None, None, None, None, None, None];
    let mut any = false;
    for (block_slot, field) in block.iter().enumerate() {
        let record = parse_moxel_header_footer_record(field)?;
        any |= record.is_some();
        slots[MOXEL_HEADER_FOOTER_PUBLICATION_ORDER[block_slot]] = record;
    }
    any.then_some(slots)
}

/// One header/footer record. `Some(None)` is the empty record `{0,0}`.
fn parse_moxel_header_footer_record(text: &str) -> Option<Option<MoxelHeaderFooter>> {
    let fields = split_1c_braced_fields(text, 0)?;
    match fields.first()?.trim() {
        "0" => {
            if fields.len() != 2 {
                return None;
            }
            let source_format_ref = fields.get(1)?.trim().parse::<usize>().ok()?;
            if source_format_ref == 0 {
                return Some(None);
            }
            Some(Some(MoxelHeaderFooter {
                source_format_ref,
                text_kind: MoxelHeaderFooterText::Absent,
                text: Vec::new(),
            }))
        }
        "16" => {
            let source_format_ref = fields.get(1)?.trim().parse::<usize>().ok()?;
            let text = parse_moxel_localized_values(fields.get(2)?)?;
            // A three-field record carries no flag and publishes `tl` like flag
            // 0: ЗУП 3.1.18 stores all six records of 32 templates this way
            // (`{16,1,{1,0}}`), and 8.3.27.2214 writes each with a `<tl>` child.
            let text_kind = match (fields.len(), fields.get(3).map(|flag| flag.trim())) {
                (3, None) | (4, Some("0")) => MoxelHeaderFooterText::Plain,
                (5, Some("1")) => MoxelHeaderFooterText::Formatted,
                _ => return None,
            };
            Some(Some(MoxelHeaderFooter {
                source_format_ref,
                text_kind,
                text,
            }))
        }
        _ => None,
    }
}

/// The single format reference six `{0,ref}` records share, if that is the shape.
pub fn parse_moxel_uniform_header_footer_format_ref(fields: &[&str]) -> Option<usize> {
    let slots = parse_moxel_header_footer_slots(fields)?;
    let mut refs = slots.iter().map(|slot| {
        slot.as_ref()
            .filter(|record| record.text_kind == MoxelHeaderFooterText::Absent)
            .map(|record| record.source_format_ref)
    });
    let first = refs.next().flatten()?;
    refs.all(|candidate| candidate == Some(first))
        .then_some(first)
}

pub fn is_sparse_moxel_column_set_default_format(format: &MoxelFormat) -> bool {
    format.font == Some(0)
        && format.width == Some(72)
        && format.height.is_none()
        && format.border.is_none()
        && format.left_border.is_none()
        && format.top_border.is_none()
        && format.right_border.is_none()
        && format.bottom_border.is_none()
        && format.border_color.is_none()
        && format.width_weight_factor.is_none()
        && format.horizontal_alignment.is_none()
        && format.vertical_alignment.is_none()
        && format.back_color.is_none()
        && format.text_color.is_none()
        && format.text_placement.is_none()
        && format.text_orientation.is_none()
        && format.fill_type.is_none()
        && format.mark_negatives.is_none()
        && format.auto_mark_incomplete.is_none()
        && format.mark_incomplete.is_none()
        && format.column_size_change.is_none()
        && format.left_margin.is_none()
        && format.top_margin.is_none()
        && format.right_margin.is_none()
        && format.bottom_margin.is_none()
}

pub fn resolve_sparse_moxel_column_set_default_format_index(
    column_sets: &mut [MoxelColumnSet],
    column_format_len: usize,
    formats: &[MoxelFormat],
    header_footer_format_ref: Option<usize>,
    source_format_map: Option<&MoxelSourceFormatMap>,
    has_explicit_sparse_column_set_default: bool,
) -> Option<usize> {
    if column_sets.is_empty() {
        return None;
    }
    let header_footer_format_index = header_footer_format_ref.and_then(|source_format_index| {
        source_format_map
            .and_then(|map| map.internal_for_source(source_format_index))
            .or_else(|| {
                moxel_internal_format_index_for_source_index(
                    source_format_index,
                    column_format_len,
                    formats.len(),
                )
            })
    });
    if column_sets.len() <= 1 {
        return header_footer_format_index;
    }
    let sparse_default_format_index = formats.iter().enumerate().find_map(|(index, format)| {
        is_sparse_moxel_column_set_default_format(format).then_some(column_format_len + index + 1)
    });
    if let Some(format_index) = sparse_default_format_index {
        if has_explicit_sparse_column_set_default {
            for column_set in column_sets.iter_mut().skip(1) {
                column_set.default_format_index = Some(format_index);
            }
        }
        return Some(format_index);
    }

    if let Some(format_index) = header_footer_format_index
        && format_index > column_format_len
    {
        if has_explicit_sparse_column_set_default {
            for column_set in column_sets.iter_mut().skip(1) {
                column_set.default_format_index = Some(format_index);
            }
        }
        return Some(format_index);
    }

    let format_index = header_footer_format_index?;
    if has_explicit_sparse_column_set_default {
        for column_set in column_sets.iter_mut().skip(1) {
            column_set.default_format_index = Some(format_index);
        }
    }
    Some(format_index)
}

pub fn moxel_internal_format<'a>(
    column_formats: &'a [MoxelFormat],
    formats: &'a [MoxelFormat],
    format_index: usize,
) -> Option<&'a MoxelFormat> {
    if format_index == 0 {
        return None;
    }
    if format_index <= column_formats.len() {
        return column_formats.get(format_index - 1);
    }
    formats.get(format_index - column_formats.len() - 1)
}

pub fn moxel_column_format_slots(column_sets: &[MoxelColumnSet], column_count: usize) -> usize {
    column_sets
        .iter()
        .flat_map(|column_set| column_set.columns.iter().map(|column| column.format_index))
        .max()
        .unwrap_or({
            if column_sets.is_empty() {
                column_count
            } else {
                0
            }
        })
}

pub fn moxel_default_format_index(
    _column_sets: &[MoxelColumnSet],
    _print_settings: Option<&MoxelPrintSettings>,
    has_default_format: bool,
    fallback: usize,
) -> Option<usize> {
    if has_default_format {
        return Some(fallback);
    }
    None
}

pub fn parse_moxel_row_column_set_ids(
    fields: &[&str],
    index: usize,
    additional_sets: &[MoxelColumnSet],
) -> Option<BTreeMap<usize, String>> {
    if additional_sets.is_empty() {
        return Some(BTreeMap::new());
    }
    let count = fields.get(index)?.trim().parse::<usize>().ok()?;
    // The declared count's only bound is the body's own length: the row
    // records have to fit behind it. The flat 4 096 this used to carry sat
    // below real documents -- ERP УХ 3.2.12.6's
    // `Reports/РегламентированныйОтчетЕФС1СЗПГос/Templates/СпискиВыбора2026Кв2`
    // declares 6 203 row/column-set pairs over six additional sets, and with
    // the table refused every one of its 6 203 rows lost the `<columnsID>`
    // the platform publishes for it.
    if count
        .checked_add(index)
        .is_none_or(|last| last >= fields.len())
    {
        return None;
    }
    if count
        .checked_mul(2)
        .and_then(|span| span.checked_add(index))
        .is_some_and(|last| last < fields.len())
    {
        let mut row_column_ids = BTreeMap::new();
        let mut pair_mode = true;
        for pair_index in 0..count {
            let row_index = fields[index + 1 + pair_index * 2]
                .trim()
                .parse::<usize>()
                .ok();
            let set_index = fields[index + 2 + pair_index * 2]
                .trim()
                .parse::<usize>()
                .ok();
            let Some(row_index) = row_index else {
                pair_mode = false;
                break;
            };
            let Some(set_index) = set_index else {
                pair_mode = false;
                break;
            };
            let Some(columns_id) = additional_sets
                .get(set_index)
                .and_then(|set| set.id.as_ref())
            else {
                pair_mode = false;
                break;
            };
            row_column_ids.insert(row_index, columns_id.clone());
        }
        if pair_mode {
            return Some(row_column_ids);
        }
    }
    let first_columns_id = additional_sets.first()?.id.as_ref()?;
    let mut row_column_ids = BTreeMap::new();
    for field in &fields[index + 1..=index + count] {
        let row_index = field.trim().parse::<usize>().ok()?;
        row_column_ids.insert(row_index, first_columns_id.clone());
    }
    Some(row_column_ids)
}

pub fn moxel_spreadsheet_height(
    rows: &[MoxelRow],
    merges: &[MoxelMerge],
    horizontal_unmerges: &[MoxelMerge],
    vertical_unmerges: &[MoxelMerge],
    areas: &[MoxelArea],
) -> usize {
    let row_max = rows
        .iter()
        .filter(|row| row.format_index > 1 || !row.cells.is_empty())
        .map(|row| row.index as i32)
        .max()
        .unwrap_or(0);
    let merge_max = merges
        .iter()
        .chain(horizontal_unmerges.iter())
        .chain(vertical_unmerges.iter())
        .map(|merge| merge.row + merge.height)
        .max()
        .unwrap_or(0);
    let area_max = areas.iter().map(|area| area.end_row).max().unwrap_or(0);
    row_max.max(merge_max).max(area_max).max(0) as usize + 1
}

/// `<indexTo>` collapses a run of adjacent cell-less rows that publish the same
/// `<row>` payload.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 spreadsheet documents, 67 707
/// published `rowsItem` elements): 361 of them carry an `indexTo`, and their
/// payloads are `empty` alone (331), `columnsID` + `empty` (14), `columnsID` +
/// `formatIndex` + `empty` (10) and `formatIndex` + `empty` (6) - never a
/// payload with a `<c>` in it.  The converse holds as a set: of the 9 573
/// adjacent pairs whose payloads are byte-equal and which the platform still
/// published separately, every single one carries cells, so "cell-less and equal
/// payload" is both necessary and sufficient over the whole corpus.
///
/// The predicate this replaces also demanded `formatIndex <= 1` and no
/// `columnsID`, which refused the 24 runs the platform collapses with one of
/// those two members present.  `is_moxel_compactable_empty_row` keeps the old
/// spelling because the structurally-empty-sheet guard is calibrated on it.
pub fn compact_moxel_empty_row_ranges(rows: &mut Vec<MoxelRow>) {
    let source = std::mem::take(rows);
    let mut compacted: Vec<MoxelRow> = Vec::with_capacity(source.len());
    // A cell-less row opens a run, and each next row extends it while its
    // index follows the previous row's and its payload equals the run's.
    let mut run_open = false;
    let mut previous_index = 0usize;
    for row in source {
        if run_open
            && let Some(head) = compacted.last_mut()
            && row.index == previous_index + 1
            && moxel_rows_publish_equal_empty_payload(head, &row)
        {
            head.index_to = Some(row.index);
            previous_index = row.index;
            continue;
        }
        run_open = row.cells.is_empty();
        previous_index = row.index;
        compacted.push(row);
    }
    *rows = compacted;
}

/// Do two cell-less rows render the same `<row>` payload? The payload is exactly
/// `columnsID` plus the projection of the format reference, and the projection
/// reads both the canonical and the source index, so both are compared.
fn moxel_rows_publish_equal_empty_payload(left: &MoxelRow, right: &MoxelRow) -> bool {
    right.cells.is_empty()
        && left.columns_id == right.columns_id
        && left.format_index == right.format_index
        && left.source_format_index == right.source_format_index
}

pub fn is_moxel_compactable_empty_row(row: &MoxelRow) -> bool {
    row.format_index <= 1 && row.columns_id.is_none() && row.cells.is_empty()
}

pub fn parse_moxel_rows(fields: &[&str]) -> Vec<MoxelRow> {
    // The row block sits right behind the header/footer block, and the scalar
    // this scan reads as its first marker is the template-mode flag, not part
    // of the block. Evidence (native 1С:УТ 11.5.27.75): field 14 is the literal
    // `2` in all 683 standalone bodies and in all five distinct blocks embedded
    // in forms, and field 15 is the stored row count; field 13 is `1` in every
    // standalone body but `0` in three of the five embedded ones. Requiring `1`
    // there therefore refused the anchor on exactly the bodies whose
    // template mode is off, and the scan then anchored somewhere else.
    let anchored_row_block =
        moxel_body_has_fixed_prefix(fields).then_some(MOXEL_HEADER_FOOTER_BLOCK_START + 6);
    let mut best_rows = Vec::new();
    for index in 3..fields.len().saturating_sub(3) {
        let is_anchor = Some(index) == anchored_row_block;
        // The marker is the row block's own record version. `2` is what the
        // 683 1С:УТ 11.5.27.75 bodies carry, but it is not the only version
        // the platform writes: ERP УХ 3.2.12.6's
        // `DataProcessors/ДокументооборотСКонтролирующимиОрганами/Templates/
        // ПечатьСертификат` and `…/ПечатьСертификатПриказФСБ50` and
        // `DataProcessors/ФормированиеРасписанияРабочихЦентров/Templates/
        // Легенда` carry `3` with the identical record layout behind it. A
        // version this reader cannot name is still refused; what is relaxed
        // is only the *structurally* anchored position, where the fixed
        // header/footer prefix -- not the marker -- is what identifies the
        // block. Every other position in this scan stays a heuristic guess
        // and keeps the single marker it was proven on.
        let marker_is_row_block = match fields.get(index + 1).map(|field| field.trim()) {
            Some("2") => true,
            Some("3") => is_anchor,
            _ => false,
        };
        if !marker_is_row_block
            || (!is_anchor && fields.get(index).map(|field| field.trim()) != Some("1"))
        {
            continue;
        }
        let Some(height) = fields
            .get(index + 2)
            .and_then(|field| field.trim().parse::<usize>().ok())
        else {
            continue;
        };
        // The structurally anchored block stating no rows is an answer, not a
        // miss: falling through to the scanning reader made it invent rows.
        // ЛИМС КОРП `Catalogs/лимсПробы/Templates/QRКод` stores `1,2,0` there
        // and the platform publishes the one default empty row `0` alone.
        if height == 0 && is_anchor {
            return vec![MoxelRow {
                index: 0,
                index_to: None,
                format_index: 1,
                source_format_index: Some(1),
                columns_id: None,
                cells: Vec::new(),
            }];
        }
        if height == 0 || height > 1_000_000 {
            continue;
        }
        // Only the structurally-verified anchor (the fixed prefix behind the
        // header/footer block) is trusted to read a forward jump in the
        // record's own index as a skipped default-format empty row rather
        // than corruption; every other position in this scan is a heuristic
        // guess whose "best length wins" comparison must not be inflated by
        // manufactured gap rows.
        let allow_forward_gap = is_anchor;
        let mut rows: Vec<MoxelRow> = Vec::new();
        let mut cursor = index + 3;
        let mut expected_row_index = 0usize;
        let mut explicit_count = 0usize;
        while explicit_count < height {
            let parsed = if allow_forward_gap {
                parse_moxel_row_at_allow_forward_gap(fields, cursor)
            } else {
                parse_moxel_row_at(fields, cursor, expected_row_index)
            };
            let Some((row, next_cursor)) = parsed else {
                break;
            };
            if next_cursor <= cursor || row.index < expected_row_index {
                break;
            }
            if row.index > expected_row_index {
                // Bound the gap so a spurious anchor cannot manufacture an
                // unbounded row list from an accidental forward-looking
                // number in unrelated data.
                if row.index - expected_row_index > MAX_MOXEL_ROW_GAP {
                    break;
                }
                // A row the stream skips is a row at the ambient default
                // format, which is exactly what a stored `0` format field
                // means -- so it is manufactured with the same shape a stored
                // row would have (`format_index` 1, `source_format_index`
                // `Some(1)`) rather than with no source index at all.
                //
                // That matters because `compact_moxel_empty_row_ranges` is
                // what turns adjacent cell-less rows with the same payload
                // into one `<indexTo>` item, and it compares the source index
                // too: a gap row carrying `None` never compared equal to the
                // stored empty row in front of it, so the run was published
                // one item per index.
                // `Catalog.ГорячиеКлавиши.Template.ПФ_MXL_ГорячиеКлавиши`
                // stores nine records and steps 3 -> 5; the platform publishes
                // the empty record 3 as `<index>3</index><indexTo>4</indexTo>`
                // and we published 3 and 4 separately. Where the row in front
                // does carry a format the run must stay separate, and the same
                // comparison keeps it separate -- see
                // `Catalog.АналитическиеПанели.Template.ШаблонВиджета`, whose
                // formatted empty row 7 is published alone and whose gap 8
                // follows as its own item.
                for gap_index in expected_row_index..row.index {
                    rows.push(MoxelRow {
                        index: gap_index,
                        index_to: None,
                        format_index: 1,
                        source_format_index: Some(1),
                        columns_id: None,
                        cells: Vec::new(),
                    });
                }
            }
            expected_row_index = row.index + 1;
            rows.push(row);
            explicit_count += 1;
            cursor = next_cursor;
        }
        if rows.len() > best_rows.len() {
            best_rows = rows;
        }
    }
    if best_rows.is_empty() {
        parse_moxel_rows_by_scanning(fields)
    } else {
        best_rows
    }
}

pub fn parse_moxel_rows_by_scanning(fields: &[&str]) -> Vec<MoxelRow> {
    let mut best_rows = Vec::new();
    let mut index = 3usize;
    while index < fields.len() {
        let Some((row, next_index)) = parse_moxel_row_start_at_for_scanning(fields, index) else {
            index += 1;
            continue;
        };
        let mut rows = vec![row];
        let mut cursor = next_index;
        while cursor < fields.len() {
            let expected_row_index = rows.last().map(|row| row.index + 1).unwrap_or(0);
            let Some((row, next_cursor)) =
                parse_moxel_row_at_for_scanning(fields, cursor, expected_row_index)
            else {
                break;
            };
            if next_cursor <= cursor {
                break;
            }
            rows.push(row);
            cursor = next_cursor;
        }
        if rows.len() > best_rows.len() {
            best_rows = rows;
        }
        index = next_index.max(index + 1);
    }
    best_rows
}

pub fn parse_moxel_row_start_at_for_scanning(
    fields: &[&str],
    index: usize,
) -> Option<(MoxelRow, usize)> {
    let expected_row_index = fields.get(index)?.trim().parse::<usize>().ok()?;
    parse_moxel_row_at_for_scanning(fields, index, expected_row_index)
}

pub fn parse_moxel_row_at(
    fields: &[&str],
    index: usize,
    expected_row_index: usize,
) -> Option<(MoxelRow, usize)> {
    if let Some(row) = parse_moxel_row_shape(
        fields,
        index,
        expected_row_index,
        MoxelRowShape {
            row_index_offset: 0,
            format_offset: 1,
            cell_count_offset: 2,
            cells_offset: 3,
            allow_empty: true,
            validate_empty_prefix: false,
        },
    ) {
        return Some(row);
    }
    parse_moxel_row_shape(
        fields,
        index,
        expected_row_index,
        MoxelRowShape {
            row_index_offset: 3,
            format_offset: 4,
            cell_count_offset: 5,
            cells_offset: 6,
            allow_empty: true,
            validate_empty_prefix: true,
        },
    )
}

/// Parses the next record in the anchored row block, accepting whatever row
/// index the record itself carries instead of requiring it to equal the
/// caller's running counter.
///
/// Evidence (ERP UH `Web_Service`, `ОстаткиИОбороты`): the stored row count
/// behind the anchor (14) is the count of records the *stream* carries, not
/// the sheet's logical row count (17, the separately-stored value that also
/// drives `<height>`). The three-row gap is exactly the rows the platform
/// publishes as `<row><empty>true</empty></row>` with no `<formatIndex>` -
/// an empty row at the ambient default format is not written to the stream
/// at all, only rows that name a member are. The next record's own index
/// then jumps past the missing ones (`4` is followed directly by a record
/// naming index `6`, skipping `5`). Requiring strict equality here read that
/// jump as corruption and stopped decoding every row after the gap.
pub fn parse_moxel_row_at_allow_forward_gap(
    fields: &[&str],
    index: usize,
) -> Option<(MoxelRow, usize)> {
    if let Some(row) = parse_moxel_row_shape_with_expectation(
        fields,
        index,
        None,
        MoxelRowShape {
            row_index_offset: 0,
            format_offset: 1,
            cell_count_offset: 2,
            cells_offset: 3,
            allow_empty: true,
            validate_empty_prefix: false,
        },
    ) {
        return Some(row);
    }
    parse_moxel_row_shape_with_expectation(
        fields,
        index,
        None,
        MoxelRowShape {
            row_index_offset: 3,
            format_offset: 4,
            cell_count_offset: 5,
            cells_offset: 6,
            allow_empty: true,
            validate_empty_prefix: true,
        },
    )
}

pub fn parse_moxel_row_at_for_scanning(
    fields: &[&str],
    index: usize,
    expected_row_index: usize,
) -> Option<(MoxelRow, usize)> {
    if let Some(row) = parse_moxel_row_shape(
        fields,
        index,
        expected_row_index,
        MoxelRowShape {
            row_index_offset: 0,
            format_offset: 1,
            cell_count_offset: 2,
            cells_offset: 3,
            allow_empty: true,
            validate_empty_prefix: false,
        },
    ) {
        return Some(row);
    }
    if expected_row_index != 0 {
        return None;
    }
    parse_moxel_row_shape(
        fields,
        index,
        expected_row_index,
        MoxelRowShape {
            row_index_offset: 3,
            format_offset: 4,
            cell_count_offset: 5,
            cells_offset: 6,
            allow_empty: true,
            validate_empty_prefix: true,
        },
    )
}

#[derive(Clone, Copy)]
pub struct MoxelRowShape {
    pub row_index_offset: usize,
    pub format_offset: usize,
    pub cell_count_offset: usize,
    pub cells_offset: usize,
    pub allow_empty: bool,
    pub validate_empty_prefix: bool,
}

pub fn parse_moxel_row_shape(
    fields: &[&str],
    index: usize,
    expected_row_index: usize,
    shape: MoxelRowShape,
) -> Option<(MoxelRow, usize)> {
    parse_moxel_row_shape_with_expectation(fields, index, Some(expected_row_index), shape)
}

/// The same record shape, but with the equality gate against a caller-known
/// index made optional. `None` accepts whatever index the record itself
/// carries: the anchored row scan uses this to detect a *forward* jump in the
/// stored index, which a stream that skips a default-formatted empty row
/// produces (evidence below), rather than folding on a plain mismatch.
fn parse_moxel_row_shape_with_expectation(
    fields: &[&str],
    index: usize,
    expected_row_index: Option<usize>,
    shape: MoxelRowShape,
) -> Option<(MoxelRow, usize)> {
    let row_index = fields
        .get(index + shape.row_index_offset)?
        .trim()
        .parse::<usize>()
        .ok()?;
    if let Some(expected_row_index) = expected_row_index
        && row_index != expected_row_index
    {
        return None;
    }
    let format_index = fields
        .get(index + shape.format_offset)?
        .trim()
        .parse::<usize>()
        .ok()?
        + 1;
    let cell_count = fields
        .get(index + shape.cell_count_offset)?
        .trim()
        .parse::<usize>()
        .ok()?;
    if (!shape.allow_empty && cell_count == 0) || cell_count > 2048 {
        return None;
    }
    if shape.validate_empty_prefix && cell_count == 0 {
        let prefix_left = fields.get(index)?.trim().parse::<usize>().ok()?;
        let prefix_right = fields.get(index + 1)?.trim().parse::<usize>().ok()?;
        if prefix_left == 0 || prefix_right == 0 {
            return None;
        }
    }
    let mut cells = Vec::with_capacity(cell_count);
    let mut cursor = index + shape.cells_offset;
    for _ in 0..cell_count {
        let column_index = fields.get(cursor)?.trim().parse::<usize>().ok()?;
        let cell = parse_moxel_cell(fields.get(cursor + 1)?, column_index)?;
        cells.push(cell);
        cursor += 2;
    }
    Some((
        MoxelRow {
            index: row_index,
            index_to: None,
            format_index,
            source_format_index: Some(format_index),
            columns_id: None,
            cells,
        },
        cursor,
    ))
}

/// Member-mask bits of a MOXCEL cell record.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 `Templates/*/Ext/Template.xml`
/// that decode as spreadsheets): the 2 025 751 cell records use the fifteen
/// masks 0, 1, 2, 4, 8, 16, 20, 24, 28, 32, 48, 52, 56, 64 and 88 and no other,
/// and every record's field count is exactly two plus the widths of the members
/// its mask names. The reader used to key off whole mask values and recognised
/// only 0, 8, 16, 24, 48 and 56, so a cell carrying any other member was read
/// against the wrong slots: the mask is a member set, not a shape name.
const MOXCEL_CELL_CONTROL_BIT: usize = 0;
const MOXCEL_CELL_VALUE_BIT: usize = 1;
const MOXCEL_CELL_DETAIL_VALUE_BIT: usize = 2;
const MOXCEL_CELL_DETAIL_PARAMETER_BIT: usize = 3;
const MOXCEL_CELL_TEXT_BIT: usize = 4;
const MOXCEL_CELL_NOTE_BIT: usize = 5;
const MOXCEL_CELL_PICTURE_PARAMETER_BIT: usize = 6;
const MOXCEL_CELL_KNOWN_MASK: usize = (1 << MOXCEL_CELL_CONTROL_BIT)
    | (1 << MOXCEL_CELL_VALUE_BIT)
    | (1 << MOXCEL_CELL_DETAIL_VALUE_BIT)
    | (1 << MOXCEL_CELL_DETAIL_PARAMETER_BIT)
    | (1 << MOXCEL_CELL_TEXT_BIT)
    | (1 << MOXCEL_CELL_NOTE_BIT)
    | (1 << MOXCEL_CELL_PICTURE_PARAMETER_BIT);

/// One typed value stored in a cell member.
///
/// Evidence: the corpus stores `{"U"}`, `{"B",0|1}`, `{"S",text}`,
/// `{"N",number}`, `{"D",yyyymmddhhmmss}`, `{"#",type,{index}}` and
/// `{"#",type,{count,{key,value}...}}`, and the platform publishes them as
/// `xsi:nil`, `xs:boolean`, `xs:string`, `xs:decimal`, `xs:dateTime`, a bare
/// `<r>` reference and `xsi:type="v8:Structure"` respectively.
///
/// `"B"` was missing, and its cost was not one cell: a cell this reader
/// refuses fails its row, and a failed row truncates the whole anchored row
/// stream from that point on. `Report.
/// РегламентированноеУведомлениеВозвратНДФЛНПДБиоресурсы.Template.
/// Титульная_2026` declares 41 rows and published 21 -- it stops on
/// `{2,32,{"B",0}}` at row 21, and native publishes exactly
/// `<v xsi:type="xs:boolean">false</v>` there. ERP УХ 3.2.12.6 publishes 1,346
/// booleans, every one of them `false`; `1` is unobserved on the stand, and is
/// read as `true` because that is the same `0`/`1` spelling every other
/// boolean in this format uses -- refusing it would truncate a row stream over
/// a value the format plainly allows.
///
/// `Structure` (a named-property bag) shares the `"#"` tag with `Reference`
/// but is told apart by its payload's own shape, not by its type uuid: a
/// `Reference` payload is the bare single-element tuple `{index}`, while a
/// `Structure` payload is `{count, {key,value}, ...}` -- a declared count
/// followed by exactly that many `{key,value}` pairs, each key itself a `"S"`
/// (string) value. Evidence: `sslbase`'s and `ssl`-demo's
/// `DataProcessors/РаботаСРезультатамиОбмена/Templates/БлокируемыеОбъекты`
/// carries `{"#",4238019d-7e49-4fc9-91db-b6b951d5cf8e,{3,{{"S","ПолученныйОбъект"},{"S","0ed0b319-..."}},{{"S","ПравилоКонвертации"},{"S","Справочник_Контрагенты"}},{{"S","ПричинаДобавления"},{"U"}}}}}`
/// at row 7's first cell's `detailValue`, and native publishes exactly three
/// `<v8:Property name="...">` children there, each with the matching
/// `<v8:Value>` (or `<v8:Value xsi:nil="true"/>` for the `{"U"}` one).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoxelCellValue {
    Nil,
    Boolean(bool),
    Text(String),
    Number(String),
    DateTime(String),
    Reference(usize),
    Structure(Vec<(String, MoxelCellValue)>),
    Array(Vec<MoxelCellValue>),
    EmptyValueList,
    /// Decoder quarantine; a spreadsheet containing this never reaches XML.
    UnmeasuredValueList,
}

impl MoxelCellValue {
    fn has_unmeasured_value_list(&self) -> bool {
        match self {
            Self::UnmeasuredValueList => true,
            Self::Array(values) => values.iter().any(Self::has_unmeasured_value_list),
            Self::Structure(properties) => properties
                .iter()
                .any(|(_, value)| value.has_unmeasured_value_list()),
            _ => false,
        }
    }
}

pub fn parse_moxel_cell_value(text: &str) -> Option<MoxelCellValue> {
    let fields = split_1c_braced_fields(text, 0)?;
    if let Some(known) = ibcmd_schema::spreadsheet_value_list::classify_fields(&fields) {
        return Some(if known {
            MoxelCellValue::EmptyValueList
        } else {
            MoxelCellValue::UnmeasuredValueList
        });
    }
    // A tag is one letter, and nothing but the quoted letter unescapes to it.
    let tag = match fields.first()?.trim() {
        "\"U\"" => "U",
        "\"B\"" => "B",
        "\"S\"" => "S",
        "\"N\"" => "N",
        "\"D\"" => "D",
        "\"#\"" => "#",
        _ => return None,
    };
    match (tag, fields.len()) {
        ("U", 1) => Some(MoxelCellValue::Nil),
        ("B", 2) => match fields.get(1)?.trim() {
            "0" => Some(MoxelCellValue::Boolean(false)),
            "1" => Some(MoxelCellValue::Boolean(true)),
            _ => None,
        },
        ("S", 2) => Some(MoxelCellValue::Text(parse_1c_string(fields.get(1)?)?)),
        ("N", 2) => {
            let number = fields.get(1)?.trim();
            number
                .chars()
                .all(|character| character.is_ascii_digit() || character == '-' || character == '.')
                .then(|| MoxelCellValue::Number(number.to_string()))
        }
        ("D", 2) => {
            let stamp = fields.get(1)?.trim();
            (stamp.len() == 14 && stamp.chars().all(|character| character.is_ascii_digit()))
                .then(|| MoxelCellValue::DateTime(stamp.to_string()))
        }
        ("#", 3) => parse_moxel_hash_payload_value(fields.get(2)?),
        _ => None,
    }
}

/// Parses the payload tuple of a `{"#", type, payload}` value: either the
/// bare single-element `{index}` a `Reference` carries, or the
/// `{count, {key,value}...}` a `Structure` carries. See `MoxelCellValue`'s
/// doc comment for the evidence distinguishing the two shapes.
fn parse_moxel_hash_payload_value(payload: &str) -> Option<MoxelCellValue> {
    let entries = split_1c_braced_fields(payload, 0)?;
    if entries.len() == 1 {
        return entries
            .first()?
            .trim()
            .parse::<usize>()
            .ok()
            .map(MoxelCellValue::Reference);
    }
    let count = entries.first()?.trim().parse::<usize>().ok()?;
    if entries.len() != count.checked_add(1)? {
        return None;
    }
    parse_moxel_structure_entries(&entries[1..])
        .or_else(|| parse_moxel_array_entries(&entries[1..]))
}

/// The `{count,{key,value}...}` payload of a `Structure`, when every entry has
/// that shape.
fn parse_moxel_structure_entries(entries: &[&str]) -> Option<MoxelCellValue> {
    let mut properties = Vec::with_capacity(entries.len());
    for entry in entries {
        let pair = split_1c_braced_fields(entry, 0)?;
        if pair.len() != 2 {
            return None;
        }
        let key = match parse_moxel_cell_value(pair.first()?)? {
            MoxelCellValue::Text(key) => key,
            _ => return None,
        };
        let value = parse_moxel_cell_value(pair.get(1)?)?;
        properties.push((key, value));
    }
    Some(MoxelCellValue::Structure(properties))
}

/// The `{count,<value>...}` payload of an `Array`, whose entries are values in
/// their own right rather than the `{key,value}` pairs a `Structure` carries.
///
/// The two shapes cannot be confused: a `Structure` entry's first member is
/// itself a value group, which no value tag (`"S"`, `"#"`, …) parses as, and
/// an `Array` entry is a whole value, which is never a bare two-member pair of
/// values. The structure reading is tried first for exactly that reason.
///
/// `DataProcessors/ФормированиеРасписанияРабочихЦентров/Templates/Легенда` of
/// ERP УХ 3.2.12.6 stores `{"#",51e7a0d2-530b-11d4-b98a-008048da3034,{1,{"#",
/// 4238019d-…,{11,…}}}}` in row 4's detail value and the platform publishes
/// `<d xsi:type="v8:Array">` with one `<v8:Value xsi:type="v8:Structure">`
/// child. With the value refused the whole row failed, and the anchored row
/// stream truncated there: the document published four of its eight rows.
fn parse_moxel_array_entries(entries: &[&str]) -> Option<MoxelCellValue> {
    let mut values = Vec::with_capacity(entries.len());
    for entry in entries {
        values.push(parse_moxel_cell_value(entry)?);
    }
    Some(MoxelCellValue::Array(values))
}

/// The base64 payload of an embedded control blob.
///
/// Evidence: the stored payload keeps its own line structure, each break
/// written as a carriage return ahead of the body's own newline; the platform
/// republishes exactly those lines joined by CRLF, including a trailing break
/// when the payload stores one. Re-wrapping at a fixed width instead loses the
/// three documents whose payload ends on a break.
fn parse_moxel_cell_control(text: &str) -> Option<String> {
    let inner = text.trim_end().strip_prefix('{')?.strip_suffix('}')?;
    let payload = inner.strip_prefix("#base64:")?;
    let mut lines = Vec::new();
    for line in payload.split('\n') {
        let line = line.trim_end_matches('\r');
        if !line.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || character == '+'
                || character == '/'
                || character == '='
        }) {
            return None;
        }
        lines.push(line);
    }
    (!lines.is_empty() && !lines[0].is_empty()).then(|| lines.join("\r\n"))
}

/// Decodes one cell record against its member mask.
///
/// Storage order is fixed and is not the publication order: the control blob,
/// the value, the detail value, the detail parameter and the picture parameter
/// come first, then the cell's text list, then the note triple, and the text
/// list's own trailing "formatted" flag closes the record -- when the record
/// carries it at all; see the flag's own note below. All 2 025 751 records of
/// the 1С:УТ 11.5.27.75 corpus are consumed exactly by this walk.
pub fn parse_moxel_cell(text: &str, column_index: usize) -> Option<MoxelCell> {
    let fields = split_1c_braced_fields(text, 0)?;
    let mask = fields.first()?.trim().parse::<usize>().ok()?;
    if mask & !MOXCEL_CELL_KNOWN_MASK != 0 {
        return None;
    }
    let has = |bit: usize| mask & (1 << bit) != 0;
    let format_index = fields
        .get(1)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .map(|value| if value == 0 { 0 } else { value + 1 })
        .unwrap_or(0);
    let mut cursor = 2usize;
    let mut take = |width: usize| {
        let at = cursor;
        cursor += width;
        at
    };
    let control_at = has(MOXCEL_CELL_CONTROL_BIT).then(|| take(2));
    let value_at = has(MOXCEL_CELL_VALUE_BIT).then(|| take(1));
    let detail_value_at = has(MOXCEL_CELL_DETAIL_VALUE_BIT).then(|| take(1));
    let detail_parameter_at = has(MOXCEL_CELL_DETAIL_PARAMETER_BIT).then(|| take(1));
    let picture_parameter_at = has(MOXCEL_CELL_PICTURE_PARAMETER_BIT).then(|| take(1));
    let text_at = has(MOXCEL_CELL_TEXT_BIT).then(|| take(1));
    let note_at = has(MOXCEL_CELL_NOTE_BIT).then(|| take(3));
    let formatted_flag_at = has(MOXCEL_CELL_TEXT_BIT).then(|| take(1));
    let mut expected = cursor;
    // The flag opens one more field, which carries the record's own formatted
    // rendering of the same text.
    let formatted_at = match formatted_flag_at.and_then(|at| fields.get(at)) {
        None => {
            // The flag is the record's last member, and a record may simply
            // stop in front of it. Measured on ERP УХ 3.2.12.6: the cells of
            // `Catalog.ВариантыНаладки.Template.Палитра` are
            // `{16,<format>,<text list>}` with no flag at all, and native
            // publishes their text as plain `<tl>` -- the file carries ten
            // `<tl>` and no `<tfl>`. Requiring the flag refused every one of
            // those cells, which failed their rows and truncated the row
            // stream to a single row against the ten the body declares.
            // Only a record that stops exactly here is accepted; any other
            // arity is still refused.
            if formatted_flag_at.is_some() {
                expected -= 1;
            }
            None
        }
        Some(flag) => match flag.trim() {
            "0" => None,
            "1" => {
                let at = expected;
                expected += 1;
                Some(at)
            }
            _ => return None,
        },
    };
    let formatted = formatted_at.is_some();
    if fields.len() != expected {
        return None;
    }

    let control = match control_at {
        None => None,
        Some(at) => {
            if fields.get(at)?.trim() != "1" {
                return None;
            }
            Some(parse_moxel_cell_control(fields.get(at + 1)?)?)
        }
    };
    let value = match value_at {
        None => None,
        Some(at) => Some(parse_moxel_cell_value(fields.get(at)?)?),
    };
    let detail_value = match detail_value_at {
        None => None,
        Some(at) => Some(parse_moxel_cell_value(fields.get(at)?)?),
    };
    let detail_parameter = match detail_parameter_at {
        None => None,
        Some(at) => Some(parse_1c_string(fields.get(at)?)?),
    };
    let picture_parameter = match picture_parameter_at {
        None => None,
        Some(at) => Some(parse_1c_string(fields.get(at)?)?),
    };
    // The member walk is strict about which slots exist; the contents of the
    // text list and of the note are read as before, so a member this reader
    // cannot spell out is dropped rather than costing the cell.
    let localized = text_at.and_then(|at| parse_moxel_localized_cell_value(fields.get(at)?));
    let has_text_member = localized.is_some();
    // An empty language on the leading item is what a parameter reference
    // stores (see `MoxelDrawingMembers::text`, the same container) -- and it
    // is also what a text list whose sole declared language is the empty one
    // stores. The container cannot separate them, so both readings are kept
    // here, the items verbatim beside the parameter the leading item would
    // name, and
    // `restore_moxel_text_of_cells_whose_format_states_no_parameter` settles
    // the cell against the `fillType` its own format states. Everything else
    // is the text list in full, every declared language included.
    let (text, parameter) = match localized {
        Some(items) if items.first().is_some_and(|first| first.lang.is_empty()) => {
            let parameter = items.first().map(|item| item.content.clone());
            (items, parameter)
        }
        // An item whose content is empty is not published. Evidence: over the
        // whole `Templates/*/Ext/Template.xml` corpus of ERP УХ 3.2.12.6,
        // 1С:УТ 11.5.27.75 and Документооборот КОРП 3.0.21.3 -- 10 163 199
        // `<tl>` and 1 610 230 `<tl/>` -- there is not one
        // `<v8:content></v8:content>` or `<v8:content/>`, so a list whose only
        // declared item is `{"ru",""}` is published as the self-closed `<tl/>`.
        // (No stored list mixes empty and non-empty content: 36 267 lists over
        // 88 decoded bodies are either wholly empty or wholly not.)
        Some(items) => (
            items
                .into_iter()
                .filter(|item| !item.content.is_empty())
                .collect::<Vec<_>>(),
            None,
        ),
        None => (Vec::new(), None),
    };
    let empty_text = has_text_member && text.is_empty() && parameter.is_none();
    // Where the record carries a formatted tail, that tail is the text the
    // platform publishes; the plain copy beside it is the same content with its
    // markup stripped. Evidence (native 1С:УТ 11.5.27.75): 16 cells in the
    // corpus carry the tail, 14 of them spell both copies identically, and in
    // the two that do not - both in `ПроверкаКонтрагента/.../Налоги` - the
    // published `<tfl>` is the tail's `<b>…</>` form and never the plain one.
    let text = formatted_at
        .and_then(|at| parse_moxel_formatted_cell_text(fields.get(at)?))
        .unwrap_or(text);
    let note = note_at.and_then(|at| parse_moxel_cell_note(&fields, at));
    Some(MoxelCell {
        column_index,
        format_index,
        source_format_index: if format_index == 0 {
            None
        } else {
            Some(format_index)
        },
        text,
        formatted_text: formatted,
        parameter,
        detail_parameter,
        picture_parameter,
        control,
        value,
        detail_value,
        note,
        empty_text,
    })
}

/// Decodes the note member, whose three fields start at `note_text_index`.
fn parse_moxel_cell_note(fields: &[&str], note_text_index: usize) -> Option<MoxelNote> {
    if fields.get(note_text_index + 1)?.trim() != "1" {
        return None;
    }

    let note_text_field = fields.get(note_text_index)?.trim();
    // The note's text is the same declared-count localized container the cell
    // text uses: `{1,<count>,{<lang>,<content>},…}`. Reading one pair and
    // dropping the rest cost every bilingual note in the corpus -- measured on
    // ERP УХ 3.2.12.6, 1С:УТ 11.5.27.75, БСП demo/base and Документооборот
    // КОРП 3.0.21.3, 1 899 notes carry 1 576 two-language texts against 323
    // one-language ones, and the platform publishes every declared item.
    let text = parse_moxel_localized_note_text(note_text_field)?;
    let note_fields = split_1c_braced_fields(fields.get(note_text_index + 2)?.trim(), 0)?;
    if note_fields.len() != 12
        || note_fields.get(1)?.trim() != "6"
        || note_fields.get(10)?.trim() != "0"
    {
        return None;
    }

    // The note's own leading record is `{16, <format>, <text>}` -- the mask
    // names one member, the localized text, and the record may stop right
    // behind it or spend one more field on a trailing `0`, exactly as the cell
    // record may stop in front of its own trailing flag. Requiring the trailing
    // field refused every note in 21 ERP УХ 3.2.12.6 templates; all 37 of their
    // note records stop at three members, while the records this reader already
    // accepted carry the fourth.
    let format_fields = split_1c_braced_fields(note_fields.first()?.trim(), 0)?;
    if !matches!(format_fields.len(), 3 | 4)
        || format_fields.first()?.trim() != "16"
        || format_fields.get(2)?.trim() != note_text_field
        || format_fields
            .get(3)
            .is_some_and(|field| field.trim() != "0")
        || parse_moxel_localized_note_text(format_fields.get(2)?.trim())? != text
    {
        return None;
    }
    let source_format_index = format_fields
        .get(1)?
        .trim()
        .parse::<usize>()
        .ok()?
        .checked_add(1)?;
    if source_format_index == 1 {
        return None;
    }
    let coordinate = |index: usize| note_fields.get(index)?.trim().parse::<i32>().ok();
    let auto_size = match note_fields.get(11)?.trim() {
        "0" => false,
        "1" => true,
        _ => return None,
    };

    Some(MoxelNote {
        format_index: source_format_index,
        source_format_index,
        text,
        begin_row: coordinate(3)?,
        begin_row_offset: coordinate(5)?,
        end_row: coordinate(7)?,
        end_row_offset: coordinate(9)?,
        begin_column: coordinate(2)?,
        begin_column_offset: coordinate(4)?,
        end_column: coordinate(6)?,
        end_column_offset: coordinate(8)?,
        auto_size,
    })
}

/// The note's localized text container `{1, <count>, {<lang>,<content>}, …}`.
///
/// The count is the record's own declaration of how many pairs follow, and the
/// record must carry exactly that many and at least one: a note the platform
/// publishes always publishes a `<text>` with items in it.
fn parse_moxel_localized_note_text(text: &str) -> Option<Vec<MoxelLocalizedValue>> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.first()?.trim() != "1" {
        return None;
    }
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    if count == 0 || fields.len() != count.checked_add(2)? {
        return None;
    }
    fields
        .iter()
        .skip(2)
        .map(|field| {
            let pair = split_1c_braced_fields(field, 0)?;
            if pair.len() != 2 {
                return None;
            }
            Some(MoxelLocalizedValue {
                lang: parse_1c_string(pair.first()?)?,
                content: parse_1c_string(pair.get(1)?)?,
            })
        })
        .collect()
}

/// The formatted tail `{1, <text list>, 1}` of a cell record.
///
/// Returns every declared language of the tail's own text list (evidence:
/// same container `parse_moxel_localized_cell_value` reads elsewhere - a
/// bilingual formatted tail declares one pair per language, not one). A
/// leading item whose language is empty marks a parameter, which the
/// formatted tail never carries, so that shape falls back to `None` exactly
/// as before.
fn parse_moxel_formatted_cell_text(text: &str) -> Option<Vec<MoxelLocalizedValue>> {
    let group = split_1c_braced_fields(text, 0)?;
    if group.len() != 3 || group.first()?.trim() != "1" || group.get(2)?.trim() != "1" {
        return None;
    }
    let items = parse_moxel_localized_cell_value(group.get(1)?)?;
    match items.first() {
        Some(first) if !first.lang.is_empty() => Some(items),
        _ => None,
    }
}

/// Every declared language of a cell/drawing text-list member.
///
/// The leading field is the item count; `Some(vec![])` is the explicit
/// `count == 0` shape (published as a self-closed element), `None` is a
/// parse failure. Evidence (native ERP УХ 3.2.12.6, bilingual corpus): a
/// record declaring `count` items carries exactly that many `{lang,
/// content}` pairs and the platform publishes every one of them - reading
/// only the first (the prior shape of this function) silently dropped every
/// language past the first on any multi-language configuration.
pub fn parse_moxel_localized_cell_value(text: &str) -> Option<Vec<MoxelLocalizedValue>> {
    let fields = split_1c_braced_fields(text, 0)?;
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    if count == 0 {
        return Some(Vec::new());
    }
    fields
        .iter()
        .skip(2)
        .take(count)
        .map(|field| {
            let pair = split_1c_braced_fields(field, 0)?;
            Some(MoxelLocalizedValue {
                lang: parse_1c_string(pair.first()?)?,
                content: parse_1c_string(pair.get(1)?)?,
            })
        })
        .collect()
}

#[allow(dead_code)]
pub fn parse_moxel_areas(fields: &[&str]) -> Vec<MoxelArea> {
    parse_moxel_named_items(fields)
        .into_iter()
        .filter_map(|item| match item {
            MoxelNamedItem::Cells(area) => Some(area),
            MoxelNamedItem::Drawing { .. } => None,
        })
        .collect()
}

pub fn parse_moxel_named_items(fields: &[&str]) -> Vec<MoxelNamedItem> {
    let shapes = root_shapes(fields);
    fields
        .iter()
        .enumerate()
        // `{count, (name, item) * count}`, `count >= 1`.
        .filter(|(index, _)| {
            root_shape_allows(shapes.as_deref(), *index, |shape| {
                shape.may_be_counted(1, usize::MAX, 2, 1)
            })
        })
        .filter_map(|(_, field)| parse_moxel_named_item_list(field))
        .next()
        .unwrap_or_default()
}

pub fn parse_moxel_print_area(fields: &[&str]) -> Option<MoxelArea> {
    let shapes = root_shapes(fields);
    fields.iter().enumerate().find_map(|(index, field)| {
        // Six bounds that lead with the area kind 1, 2 or 3.
        if !root_shape_allows(shapes.as_deref(), index, |shape| {
            shape.len == 6 && (1..=3).contains(&shape.head)
        }) {
            return None;
        }
        let bounds = split_1c_braced_fields(field, 0)?;
        if bounds.len() != 6 {
            return None;
        }
        parse_moxel_bounds_area(&bounds, String::new())
    })
}

/// The four palette slots the group and header colours name, counted from the
/// print-area record: the record is followed by ten scalars and these are the
/// last four of them.
const MOXEL_GROUP_HEADER_COLOR_SLOT_OFFSET: usize = 7;

/// The four colours in publication order, each with the role default it is
/// measured against. A slot resolving to its role's default is not published.
///
/// Evidence (native 1С:УТ 11.5.27.75): 611 of the 683 spreadsheet templates
/// carry the print-area record this reads from, and for all 611 the four slots
/// resolved this way reproduce the published set exactly - which four elements
/// appear and what each one says - with no counterexample. Five documents
/// publish anything at all: four publish all four elements and
/// `СообщениеОбменСБанками/.../ЭД_ИзвещениеОСостоянииДепозита_ru` publishes
/// `groupsColor` alone, because only its slot differs from the role default.
const MOXEL_GROUP_HEADER_COLOR_ROLES: [(&str, &str); 4] = [
    ("groupsBackColor", "style:FormBackColor"),
    ("groupsColor", "style:FormTextColor"),
    ("headersBackColor", "style:FormBackColor"),
    ("headersColor", "style:FormTextColor"),
];

/// The empty print-area record `{0,-1,-1,-1,-1,<uuid>}`, taken as the anchor.
fn moxel_print_area_anchor(fields: &[&str]) -> Option<usize> {
    fields.iter().enumerate().rev().find_map(|(index, field)| {
        let record = split_1c_braced_fields(field, 0)?;
        (record.len() == 6
            && record.first()?.trim() == "0"
            && record[1..5].iter().all(|value| value.trim() == "-1")
            && parse_uuid_field(record.get(5)?.trim()).is_some())
        .then_some(index)
    })
}

/// The repeating band, the first four of the ten scalars behind the print-area
/// record. `<repeatRows>` is the only repeat element the stand publishes.
///
/// Evidence (Документооборот КОРП 3.0.21.3, the only configuration of the stand
/// that publishes the element at all): all seven documents that publish
/// `<repeatRows>` carry a non-zero pair in the first two slots and zero in the
/// next two, and the published `<beginRow>`/`<endRow>` are exactly that pair -
/// `ПФ_MXL_ИтоговаяЗапись` 6/9, `ПФ_MXL_ВнутренняяОпись` 7/9,
/// `ПФ_MXL_НоменклатураДел` 9/11, `ПФ_MXL_РеестрЭД` 10/12,
/// `ПФ_MXL_НоменклатураДелПодразделения` 11/13, `ПФ_MXL_Опись` 12/14,
/// `ПФ_MXL_Акт` 19/21 - each with `<beginColumn>0</beginColumn>` and
/// `<endColumn>0</endColumn>`. Every other document of the configuration stores
/// `0,0,0,0` there and publishes nothing.
///
/// No document of the stand stores a non-zero third or fourth slot, so what the
/// platform writes for one is not measured here: such a record is left unspelled
/// rather than guessed into a `<repeatRows>` band of its own.
const MOXEL_REPEAT_ROWS_SLOT_OFFSET: usize = 1;

pub fn parse_moxel_repeat_rows(fields: &[&str]) -> Option<MoxelArea> {
    let anchor = moxel_print_area_anchor(fields)?;
    let mut slots = [0i32; 4];
    for (offset, slot) in slots.iter_mut().enumerate() {
        *slot = fields
            .get(anchor + MOXEL_REPEAT_ROWS_SLOT_OFFSET + offset)?
            .trim()
            .parse::<i32>()
            .ok()?;
    }
    let [begin_row, end_row, begin_column, end_column] = slots;
    if (begin_row == 0 && end_row == 0) || begin_column != 0 || end_column != 0 {
        return None;
    }
    Some(MoxelArea {
        name: String::new(),
        area_type: "Rows",
        begin_column,
        begin_row,
        end_column,
        end_row,
        columns_id: None,
    })
}

pub fn parse_moxel_group_header_colors(
    fields: &[&str],
    style_refs: &[Option<String>],
) -> [Option<String>; 4] {
    let mut colors: [Option<String>; 4] = [None, None, None, None];
    let Some(anchor) = moxel_print_area_anchor(fields) else {
        return colors;
    };
    for (role, (_, default)) in MOXEL_GROUP_HEADER_COLOR_ROLES.iter().enumerate() {
        let Some(slot) = fields
            .get(anchor + MOXEL_GROUP_HEADER_COLOR_SLOT_OFFSET + role)
            .and_then(|field| field.trim().parse::<usize>().ok())
        else {
            continue;
        };
        let Some(Some(color)) = style_refs.get(slot) else {
            continue;
        };
        if color != default {
            colors[role] = Some(color.clone());
        }
    }
    colors
}

pub fn parse_moxel_fonts(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> Result<Vec<MoxelFont>, MxlDiagnostic> {
    parse_moxel_fonts_with_scale(fields, object_refs, AbsoluteFontScale::PreserveMask)
        .map(|run| run.fonts)
}

#[derive(Default)]
struct DecodedFonts {
    fonts: Vec<MoxelFont>,
    has_masked_scale: bool,
    unresolved_font_styles: usize,
}

// The native writer places the counted format and font tables immediately
// after the print area and its ten scalars. Require the preceding empty string
// and print properties too, since other areas have the same bounds.
fn moxel_font_span(fields: &[&str]) -> Option<std::ops::Range<usize>> {
    let mut candidates = fields.iter().enumerate().filter_map(|(index, marker)| {
        if marker.trim() != "\"\"" {
            return None;
        }
        let [properties, area, tail @ ..] = fields.get(index + 1..)? else {
            return None;
        };
        if !properties.trim().starts_with('{') {
            return None;
        }
        let bounds = split_1c_braced_fields(area, 0)?;
        let [kind, left, top, right, bottom, uuid] = &*bounds else {
            return None;
        };
        if !matches!(*kind, "0" | "1" | "2" | "3")
            || [left, top, right, bottom]
                .iter()
                .any(|v| v.parse::<i32>().is_err())
            || parse_uuid_field(uuid).is_none()
        {
            return None;
        }
        let scalar_count =
            MOXEL_GROUP_HEADER_COLOR_SLOT_OFFSET - 1 + MOXEL_GROUP_HEADER_COLOR_ROLES.len();
        let (scalars, tables) = tail.split_at_checked(scalar_count)?;
        if scalars.iter().any(|v| v.trim().parse::<i32>().is_err()) {
            return None;
        }
        let (count, rest) = tables.split_first()?;
        let (formats, rest) = rest.split_at_checked(count.trim().parse().ok()?)?;
        if !formats.iter().all(|f| f.trim().starts_with('{')) {
            return None;
        }
        let (count, rest) = rest.split_first()?;
        let (fonts, _) = rest.split_at_checked(count.trim().parse().ok()?)?;
        let start = fields.len() - rest.len();
        Some(start..start + fonts.len())
    });
    let span = candidates.next()?;
    candidates.next().is_none().then_some(span)
}

// Standalone runs and other layouts lack a confirmed table boundary.
// Refuse damage only with descriptor-specific framing. In particular the
// third member of a column set is a UUID, never a numeric member mask.
fn is_moxel_font_descriptor(parts: &[&str]) -> bool {
    match parts {
        ["7", "0", _, .., face, "1", _] if parts.len() == 19 => face.starts_with('"'),
        ["6" | "7", "0", _, .., face, "1"] if parts.len() == 18 => face.starts_with('"'),
        ["7", "1" | "2", mask, reference, ..] => {
            mask.parse::<usize>().is_ok() && reference.starts_with('{')
        }
        ["7", "3", "0", "1", _] => true,
        ["7", "3", mask, _, "1", _] => mask.parse::<usize>().ok() == Some(MOXCEL_FONT_HEIGHT_MASK),
        _ => false,
    }
}

fn parse_moxel_fonts_with_scale(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
    policy: AbsoluteFontScale,
) -> Result<DecodedFonts, MxlDiagnostic> {
    let shapes = root_shapes(fields);
    let span = moxel_font_span(fields);
    let mut run = DecodedFonts::default();
    for index in span.clone().unwrap_or(0..fields.len()) {
        if span.is_none()
            && !root_shape_allows(shapes.as_deref(), index, |shape| {
                shape.leads_with(7) || shape.leads_with(6)
            })
        {
            continue;
        }
        let field = fields[index];
        let parts = split_1c_braced_fields(field, 0);
        match parts
            .as_deref()
            .and_then(|parts| parse_font_record(parts, object_refs, policy))
        {
            Some(FontRecord::Resolved(font, masked)) => {
                run.has_masked_scale |= masked;
                run.fonts.push(font);
            }
            Some(FontRecord::UnresolvedStyle) => run.unresolved_font_styles += 1,
            None if span.is_none() && !parts.as_deref().is_some_and(is_moxel_font_descriptor) => {}
            None => {
                return Err(MxlDiagnostic::decoder(
                    "mxl.decoder.font",
                    format!("native MOXCEL font at field {index} cannot be decoded: {field}"),
                ));
            }
        }
    }
    Ok(run)
}

/// Member-mask bits of a MOXCEL font descriptor.
///
/// Evidence: the 3 143 font descriptors of the 674 distinct MOXCEL bodies
/// behind the 683 spreadsheet templates of 1С:УТ 11.5.27.75 use bits 0..=5 and
/// bit 9 and no other bit, and the variable-length forms carry exactly one
/// field per member bit. Absolute descriptors have a fixed layout instead.
const MOXCEL_FONT_FACE_NAME_BIT: usize = 0;
const MOXCEL_FONT_HEIGHT_BIT: usize = 1;
/// Presence mask of the height member in a MOXCEL font descriptor.
pub const MOXCEL_FONT_HEIGHT_MASK: usize = 1 << MOXCEL_FONT_HEIGHT_BIT;
const MOXCEL_FONT_WEIGHT_BIT: usize = 2;
const MOXCEL_FONT_ITALIC_BIT: usize = 3;
const MOXCEL_FONT_UNDERLINE_BIT: usize = 4;
const MOXCEL_FONT_STRIKEOUT_BIT: usize = 5;
const MOXCEL_FONT_SCALE_BIT: usize = 9;
const MOXCEL_FONT_KNOWN_MASK: usize = (1 << MOXCEL_FONT_FACE_NAME_BIT)
    | (1 << MOXCEL_FONT_HEIGHT_BIT)
    | (1 << MOXCEL_FONT_WEIGHT_BIT)
    | (1 << MOXCEL_FONT_ITALIC_BIT)
    | (1 << MOXCEL_FONT_UNDERLINE_BIT)
    | (1 << MOXCEL_FONT_STRIKEOUT_BIT)
    | (1 << MOXCEL_FONT_SCALE_BIT);
/// Members appear in slot order, which puts the face name last.
const MOXCEL_FONT_MEMBER_ORDER: [usize; 6] = [
    MOXCEL_FONT_HEIGHT_BIT,
    MOXCEL_FONT_WEIGHT_BIT,
    MOXCEL_FONT_ITALIC_BIT,
    MOXCEL_FONT_UNDERLINE_BIT,
    MOXCEL_FONT_STRIKEOUT_BIT,
    MOXCEL_FONT_FACE_NAME_BIT,
];
const MOXCEL_FONT_BOLD_WEIGHT: usize = 700;

fn moxel_font_mask_has(mask: usize, bit: usize) -> bool {
    mask >> bit & 1 == 1
}

#[cfg(test)]
mod native_font_tests {
    use super::*;

    fn xml(record: &str) -> Option<String> {
        parse_moxel_font(record, &BTreeMap::new()).map(|font| {
            let mut output = String::new();
            push_moxel_font_xml(&mut output, &font);
            output
        })
    }

    #[test]
    fn auto_font_retains_the_measured_height_member() {
        assert_eq!(
            xml("{7,3,2,90,1,100}"),
            Some("\t<font height=\"9\" kind=\"AutoFont\"/>\r\n".to_owned())
        );
        assert_eq!(
            xml("{7,3,0,1,100}"),
            Some("\t<font kind=\"AutoFont\"/>\r\n".to_owned())
        );
        assert_eq!(
            xml("{7,3,2,95,1,100}"),
            Some("\t<font height=\"9.5\" kind=\"AutoFont\"/>\r\n".to_owned())
        );
    }

    #[test]
    fn column_set_with_default_three_does_not_hide_a_later_auto_font() {
        let columns = "{7,3,00000000-0000-0000-0000-000000000000,1,0,11}";
        assert!(parse_moxel_column_set(columns).is_some());
        let fonts = parse_moxel_fonts(&[columns, "{7,3,0,1,100}"], &BTreeMap::new()).unwrap();
        assert_eq!(fonts.len(), 1);
        assert_eq!(fonts[0].kind, "AutoFont");
    }

    #[test]
    fn unresolved_style_is_skipped_only_after_validating_the_descriptor() {
        let refs = BTreeMap::new();
        let style = "{7,2,0,{0,11111111-1111-1111-1111-111111111111},1,100}";
        let fonts = parse_moxel_fonts(&[style, "{7,3,2,90,1,100}"], &refs).unwrap();
        assert_eq!(fonts.len(), 1);
        assert_eq!(fonts[0].height.as_deref(), Some("9"));
        for bad in [
            style.replace(",100}", ",bad}"),
            style.replace(",2,0,", ",2,2,"),
        ] {
            assert!(parse_moxel_fonts(&[&bad], &refs).is_err());
        }
    }

    #[test]
    fn malformed_descriptors_are_errors_but_column_ids_are_not_fonts() {
        let refs = BTreeMap::new();
        let columns = "{7,0,00000000-0000-0000-0000-000000000000,1,0,11}";
        assert!(parse_moxel_fonts(&[columns], &refs).unwrap().is_empty());
        for bad in [
            r#"{7,0,575,90,0,0,0,400,0,0,0,0,0,0,0,0,"Arial",1}"#,
            "{7,1,0,{0},1,-1}",
            "{7,2,0,{-20},1,bad}",
            "{7,3,0,1,-1}",
        ] {
            let Err(error) = parse_moxel_fonts(&[columns, bad, "{7,3,0,1,100}"], &refs) else {
                panic!("accepted {bad}");
            };
            assert!(error.to_string().contains(bad));
        }
    }

    #[test]
    fn sparse_font_remapping_still_excludes_masked_absolute_runs() {
        let records = [
            r#"{7,0,575,90,0,0,0,400,0,0,0,0,0,0,0,0,"Arial",1,100}"#,
            r#"{7,0,575,90,0,0,0,400,0,0,0,0,0,0,0,0,"Tahoma",1,100}"#,
            r#"{7,0,63,90,0,0,0,400,0,0,0,0,0,0,0,0,"Verdana",1,110}"#,
        ];
        for policy in [AbsoluteFontScale::Stored, AbsoluteFontScale::OmitDefault] {
            let run = parse_moxel_fonts_with_scale(&records, &BTreeMap::new(), policy).unwrap();
            assert_eq!(run.fonts.len(), 3);
            assert_eq!(run.fonts[2].scale, Some(110));
            assert!(!MoxelSourceFontMap::eligible(
                &run.fonts,
                run.has_masked_scale
            ));
            let explicit =
                parse_moxel_fonts_with_scale(&records[..2], &BTreeMap::new(), policy).unwrap();
            assert!(MoxelSourceFontMap::eligible(
                &explicit.fonts,
                explicit.has_masked_scale
            ));
        }
    }

    #[test]
    fn absolute_font_keeps_the_stored_scale_for_every_mask() {
        for mask in [63, 127, 575] {
            for scale in [100, 110] {
                let record =
                    format!(r#"{{7,0,{mask},90,0,0,0,400,0,0,0,0,0,0,0,0,"Arial",1,{scale}}}"#);
                let font = parse_moxel_font(&record, &BTreeMap::new()).unwrap();
                assert_eq!(font.scale, Some(scale));
                let masked = parse_masked_font(&record, &BTreeMap::new()).unwrap();
                assert_eq!(masked.scale, (mask != 63).then_some(scale));
            }
        }
    }

    #[test]
    fn oem_fixed_font_retains_reference_and_explicit_members() {
        assert_eq!(
            xml("{7,1,3,{1},120,\"Arial\",1,100}"),
            Some(
                concat!(
                    "\t<font xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\"",
                    " ref=\"sys:OEMFixedFont\" faceName=\"Arial\" height=\"12\"",
                    " kind=\"WindowsFont\"/>\r\n"
                )
                .to_owned()
            )
        );
    }

    #[test]
    fn chart_system_font_references_declare_their_namespace() {
        for (code, name) in [
            (1, "OEMFixedFont"),
            (0, "DefaultGUIFont"),
            (2, "ANSIFixedFont"),
            (3, "ANSIVariableFont"),
            (4, "SystemFont"),
        ] {
            let font = parse_moxel_font(
                &format!("{{7,1,3,{{{code}}},120,\"Arial\",1,100}}"),
                &BTreeMap::new(),
            )
            .unwrap();
            for tag in ["ttlFont", "legFont", "chFont"] {
                let mut output = String::new();
                push_moxel_chart_font_xml(&mut output, tag, &font);
                assert_eq!(
                    output,
                    format!(
                        "\t\t\t<d3p1:{tag} xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" ref=\"sys:{name}\" faceName=\"Arial\" height=\"12\" kind=\"WindowsFont\"/>\r\n"
                    )
                );
            }
        }
        for (code, name) in [
            ("0", "DefaultGUIFont"),
            ("1", "OEMFixedFont"),
            ("2", "ANSIFixedFont"),
            ("3", "ANSIVariableFont"),
            ("4", "SystemFont"),
        ] {
            assert_eq!(moxel_system_font_index(&format!("sys:{name}")), Some(code));
            assert_eq!(moxel_system_font_index(name), Some(code));
        }
        let font = parse_moxel_font("{7,3,2,90,1,100}", &BTreeMap::new()).unwrap();
        let mut output = String::new();
        push_moxel_chart_font_xml(&mut output, "ttlFont", &font);
        assert_eq!(
            output,
            "\t\t\t<d3p1:ttlFont height=\"9\" kind=\"AutoFont\"/>\r\n"
        );
    }

    #[test]
    fn font_profiles_reject_unknown_members_and_keep_existing_system_refs() {
        for record in [
            "{7,3,0,90,1,100}",
            "{7,3,2,1,100}",
            "{7,3,2,90,91,1,100}",
            "{7,3,4,90,1,100}",
            "{7,3,514,90,1,100}",
            "{7,3,2,\"90\",1,100}",
            "{7,3,2,90,0,100}",
            "{7,3,2,90,1,101}",
            "{7,1,0,{999},1,100}",
            "{7,1,3,{1},120,1,100}",
        ] {
            assert_eq!(xml(record), None, "{record}");
        }
        for (code, name) in [(0, "DefaultGUIFont"), (2, "ANSIFixedFont")] {
            assert_eq!(
                xml(&format!("{{7,1,0,{{{code}}},1,100}}")),
                Some(format!(
                    "\t<font xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\" ref=\"sys:{name}\" kind=\"WindowsFont\"/>\r\n"
                ))
            );
        }
    }
}

/// Style items a font descriptor can name by predefined index. A code no
/// row names stays the code itself -- what 8.3.27.2214 writes for every one
/// of them -- rather than dropping the font and shifting every later index.
fn moxel_predefined_font_style_ref(index: &str) -> Option<String> {
    let code = index.parse::<i32>().ok().filter(|code| *code < 0)?;
    let numeric = code.to_string();
    // Only canonical negative tokens acquired names in this reader. Other
    // accepted spellings (for example `-020`) retain the numeric fallback.
    if index == numeric
        && ibcmd_1c_vocab::style_item::FontDomain::MoxelNamed
            .by_code(code)
            .is_some()
    {
        ibcmd_1c_vocab::spellings::style_font(code)
    } else {
        Some(numeric)
    }
}

/// A spreadsheet's XML with the 8.5 standard style fonts written by code, as
/// the 2.20 dialect does. A configuration style item of the same name keeps
/// its name.
pub fn with_v85_style_fonts_by_code(
    mut xml: String,
    object_refs: &BTreeMap<String, String>,
) -> String {
    for item in ibcmd_1c_vocab::style_item::FontDomain::MoxelV85.items() {
        let (name, code) = (item.name, item.code);
        let spelled = format!("<font ref=\"style:{name}\"");
        if !xml.contains(&spelled) {
            continue;
        }
        let own = format!("StyleItem.{name}");
        if object_refs.values().any(|reference| *reference == own) {
            continue;
        }
        xml = xml.replace(&spelled, &format!("<font ref=\"{code}\""));
    }
    xml
}

/// System fonts a Windows-font descriptor can name by index, and the index the
/// platform stores. `ANSIVariableFont` (3) and `SystemFont` (4) are measured on
/// the platform's own matrix probes: 8.3.27.2214 stores `{3}` / `{4}` and
/// exports the names back.
const MOXEL_SYSTEM_FONTS: &[(&str, &str)] = &[
    ("0", "DefaultGUIFont"),
    ("1", "OEMFixedFont"),
    ("2", "ANSIFixedFont"),
    ("3", "ANSIVariableFont"),
    ("4", "SystemFont"),
];

/// System fonts a Windows-font descriptor can name by index.
fn moxel_system_font_ref(index: &str) -> Option<String> {
    MOXEL_SYSTEM_FONTS
        .iter()
        .find_map(|(code, name)| (*code == index).then(|| format!("sys:{name}")))
}

/// The stored index of a system font a Windows-font descriptor names.
pub fn moxel_system_font_index(reference: &str) -> Option<&'static str> {
    let name = reference.strip_prefix("sys:").unwrap_or(reference);
    MOXEL_SYSTEM_FONTS
        .iter()
        .find_map(|(code, candidate)| (*candidate == name).then_some(*code))
}

// Charts, embedded sheets and standalone decoders keep their previous XML
// until the template measurements are confirmed for those surfaces.
fn parse_masked_font(text: &str, object_refs: &BTreeMap<String, String>) -> Option<MoxelFont> {
    parse_font_record(
        &split_1c_braced_fields(text, 0)?,
        object_refs,
        AbsoluteFontScale::PreserveMask,
    )?
    .resolved()
}

pub fn parse_moxel_font(text: &str, object_refs: &BTreeMap<String, String>) -> Option<MoxelFont> {
    parse_font_record(
        &split_1c_braced_fields(text, 0)?,
        object_refs,
        AbsoluteFontScale::Stored,
    )?
    .resolved()
}

enum FontRecord {
    Resolved(MoxelFont, bool),
    UnresolvedStyle,
}

impl FontRecord {
    fn resolved(self) -> Option<MoxelFont> {
        match self {
            Self::Resolved(font, _) => Some(font),
            Self::UnresolvedStyle => None,
        }
    }
}

fn parse_font_record(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
    policy: AbsoluteFontScale,
) -> Option<FontRecord> {
    let legacy_absolute = match fields.first()?.trim() {
        "6" if fields.len() == 18 && fields[1].trim() == "0" && fields[17].trim() == "1" => true,
        "7" => false,
        _ => return None,
    };
    let mut masked_scale = false;
    let font = match fields.get(1)?.trim() {
        // AutoFont omits the reference field. Preserve the empty profile and
        // the native height-only member mask; other profiles stay unsupported.
        "3" => {
            let height = match fields {
                [_, _, mask, tail, scale]
                    if mask.trim() == "0" && tail.trim() == "1" && scale.trim() == "100" =>
                {
                    None
                }
                [_, _, mask, height, tail, scale]
                    if mask.trim().parse::<usize>().ok() == Some(MOXCEL_FONT_HEIGHT_MASK)
                        && tail.trim() == "1"
                        && scale.trim() == "100" =>
                {
                    Some(format_moxel_font_height(
                        height.trim().parse::<usize>().ok()?,
                    ))
                }
                _ => return None,
            };
            Some(MoxelFont {
                ref_name: None,
                face_name: None,
                height,
                bold: None,
                italic: None,
                underline: None,
                strikeout: None,
                kind: "AutoFont",
                scale: None,
            })
        }
        // An absolute descriptor writes every slot, so its members are read at
        // fixed offsets. Field 2 was gated on the one mask 1С:УТ ever showed
        // there (`MOXCEL_FONT_KNOWN_MASK`), but ERP UH `Web_Service`
        // (`ОборотноСальдоваяВедомостьПоСчету`, five records, and
        // `ОстаткиИОбороты`, five more) stores 0, 2, 4, 6 there instead across
        // records whose remaining eighteen fields are otherwise the same
        // fixed shape and whose face/height/weight/style bytes the platform
        // publishes unchanged - the arity (`fields.len() == 19`) already
        // names this shape, so an extra equality on an unused field only
        // rejected valid records.
        "0" if fields.len() == 19 || legacy_absolute => {
            let mask = fields.get(2)?.trim().parse::<usize>().ok()?;
            let height_raw = fields.get(3)?.trim().parse::<usize>().ok()?;
            let weight = fields.get(7)?.trim().parse::<usize>().ok()?;
            let scale = if legacy_absolute {
                100
            } else {
                fields.get(18)?.trim().parse::<usize>().ok()?
            };
            masked_scale =
                !legacy_absolute && mask == MOXCEL_FONT_KNOWN_MASK & !(1 << MOXCEL_FONT_SCALE_BIT);
            Some(MoxelFont {
                ref_name: None,
                face_name: Some(parse_1c_string(fields.get(16)?)?),
                height: Some(format_moxel_font_height(height_raw)),
                bold: Some(weight >= MOXCEL_FONT_BOLD_WEIGHT),
                italic: Some(fields.get(8)?.trim() != "0"),
                underline: Some(fields.get(9)?.trim() != "0"),
                strikeout: Some(fields.get(10)?.trim() != "0"),
                kind: "Absolute",
                scale: if masked_scale
                    && matches!(
                        policy,
                        AbsoluteFontScale::PreserveMask | AbsoluteFontScale::ExternalExplicit
                    ) {
                    None
                } else {
                    Some(scale)
                },
            })
        }
        kind @ ("1" | "2") => {
            let reference = split_1c_braced_fields(fields.get(3)?, 0)?;
            let (ref_name, kind) = if kind == "1" {
                if reference.len() != 1 {
                    return None;
                }
                (
                    Some(moxel_system_font_ref(reference.first()?.trim())?.to_string()),
                    "WindowsFont",
                )
            } else {
                let style_ref = match reference.len() {
                    1 => Some(moxel_predefined_font_style_ref(reference.first()?.trim())?),
                    2 if reference.first()?.trim() == "0" => {
                        let uuid = parse_uuid_field(reference.get(1)?.trim())?;
                        object_refs
                            .get(&uuid)
                            .and_then(|reference| reference.strip_prefix("StyleItem."))
                            .map(|name| format!("style:{name}"))
                    }
                    _ => return None,
                };
                (style_ref, "StyleItem")
            };
            let mask = fields.get(2)?.trim().parse::<usize>().ok()?;
            if mask & !MOXCEL_FONT_KNOWN_MASK != 0 {
                return None;
            }
            let members = MOXCEL_FONT_MEMBER_ORDER
                .iter()
                .copied()
                .filter(|bit| moxel_font_mask_has(mask, *bit))
                .collect::<Vec<_>>();
            // Four framing fields, one field per member bit, then the two
            // trailing slots the descriptor always carries.
            if fields.len() != members.len() + 6 || fields.get(fields.len() - 2)?.trim() != "1" {
                return None;
            }
            let mut face_name = None;
            let mut height = None;
            let mut bold = None;
            let mut italic = None;
            let mut underline = None;
            let mut strikeout = None;
            for (bit, value) in members.iter().copied().zip(fields.iter().skip(4)) {
                match bit {
                    MOXCEL_FONT_FACE_NAME_BIT => face_name = Some(parse_1c_string(value)?),
                    MOXCEL_FONT_HEIGHT_BIT => {
                        height = Some(format_moxel_font_height(
                            value.trim().parse::<usize>().ok()?,
                        ));
                    }
                    MOXCEL_FONT_WEIGHT_BIT => {
                        bold = Some(value.trim().parse::<usize>().ok()? >= MOXCEL_FONT_BOLD_WEIGHT);
                    }
                    MOXCEL_FONT_ITALIC_BIT => italic = Some(value.trim() != "0"),
                    MOXCEL_FONT_UNDERLINE_BIT => underline = Some(value.trim() != "0"),
                    MOXCEL_FONT_STRIKEOUT_BIT => strikeout = Some(value.trim() != "0"),
                    _ => return None,
                }
            }
            let stored_scale = fields.last()?.trim().parse::<usize>().ok()?;
            let scale = moxel_font_mask_has(mask, MOXCEL_FONT_SCALE_BIT).then_some(stored_scale);
            // Skip an unresolved style only after checking the complete
            // descriptor, including the scale even when its bit is clear.
            let Some(ref_name) = ref_name else {
                return Some(FontRecord::UnresolvedStyle);
            };
            Some(MoxelFont {
                ref_name: Some(ref_name),
                face_name,
                height,
                bold,
                italic,
                underline,
                strikeout,
                kind,
                scale,
            })
        }
        _ => None,
    }?;
    Some(FontRecord::Resolved(font, masked_scale))
}

pub fn format_moxel_font_height(raw_height: usize) -> String {
    if raw_height.is_multiple_of(10) {
        (raw_height / 10).to_string()
    } else {
        format!("{}.{}", raw_height / 10, raw_height % 10)
    }
}

fn resolved_moxel_line_from_parents(
    parents: &[ResolvedMoxelLine],
    line: MoxelLine,
    transformation: MoxelLineTransformation,
) -> ResolvedMoxelLine {
    let raw_parents = parents
        .iter()
        .flat_map(|parent| parent.raw_parents.iter().copied())
        .collect::<Vec<_>>();
    let mut transformations = parents
        .iter()
        .flat_map(|parent| parent.transformations.iter().cloned())
        .collect::<Vec<_>>();
    transformations.push(transformation);
    ResolvedMoxelLine {
        line,
        raw_parents,
        transformations,
        format_support: Vec::new(),
        ambiguous: false,
        fail_closed: false,
    }
}

fn finalize_moxel_line_slots(
    mut lines: Vec<ResolvedMoxelLine>,
    formats: &[MoxelFormat],
) -> Vec<ResolvedMoxelLine> {
    for (output_slot, line) in lines.iter_mut().enumerate() {
        line.format_support = moxel_line_format_support(formats, output_slot);
    }
    lines
}

#[doc(hidden)]
pub fn parse_moxel_lines(
    fields: &[&str],
    formats: &[MoxelFormat],
    shift_default_line_styles: bool,
) -> Vec<ResolvedMoxelLine> {
    parse_moxel_lines_with_raw_spans(fields, &[], formats, shift_default_line_styles)
}

/// Root slot of the MOXCEL line table.  It sits directly behind the language
/// settings and the column-size descriptor and holds the document's shared
/// `<line>` resources verbatim.
const MOXEL_LINE_TABLE_FIELD: usize = 5;
/// Line-kind identities carried by every line descriptor.
const MOXEL_CELL_LINE_KIND: &str = "f527dc88-1d39-40b3-bcbb-d98b690ead68";
const MOXEL_DRAWING_LINE_KIND: &str = "b7438842-27cc-42a3-846f-2250cd9c1bc3";
/// The kind an empty placeholder slot carries: it names no line kind because
/// it names no line.
const MOXEL_NIL_LINE_KIND: &str = "00000000-0000-0000-0000-000000000000";
/// A shared line table is a document-level resource, not per-cell data.
const MAX_MOXEL_LINE_TABLE_ENTRIES: usize = 2048;
const MAX_MOXEL_LINE_WIDTH: usize = 1024;

/// Drawing-line ordinals are independent of cell-line ordinals.
pub const MOXEL_DRAWING_LINE_STYLES: &[&str] = &[
    "None",
    "Solid",
    "Dashed",
    "Dotted",
    "DashDotted",
    // Code 5. The platform's own body for a `DashDottedDotted` drawing line
    // stores `{0},5,…` (matrix case `LineDrawingDashDottedDotted`, 8.3.27.2214),
    // and the palette reader must answer the same name back.
    "DashDottedDotted",
];

/// Decodes the document's shared line table from its own root slot.
///
/// Shape: `{count, (1, {4,0,{0},style,width,slot,kind,0}, 0) * count}`.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 604 spreadsheet templates the dump
/// emits): the declared count equals the published `<line>` count in every one
/// of the 604 documents — 0 mismatches — and the 1296 descriptor/line pairs
/// collapse onto 15 distinct descriptors, each mapping to exactly one published
/// line. `width` is the published width and `style`/`kind` decode as below.
/// A descriptor that does not match this shape is refused rather than guessed.
///
/// The style code is read against the descriptor's own line kind: the two
/// `v8ui` enumerations do not share an ordering. Re-measured over all 683
/// spreadsheet templates (1495 descriptor/line pairs, 0 count mismatches),
/// cell lines publish 0 None, 1 Solid, 2 Dotted, 3 Double, 4 ThinDashed,
/// 5 ThickDashed, 6 LargeDashed - while drawing lines publish 0 None (253),
/// 1 Solid (2) and **3 Dotted** (29). Reading 3 as the cell enum's `Double`
/// mislabelled every one of those 29 drawing lines. No other drawing code
/// occurs in the corpus, so any other pairing is a typed refusal rather than
/// a guess at the rest of that enumeration.
pub fn parse_moxel_line_table(fields: &[&str]) -> Option<Vec<MoxelLine>> {
    let entries = split_1c_braced_fields(fields.get(MOXEL_LINE_TABLE_FIELD)?, 0)?;
    let count = entries.first()?.trim().parse::<usize>().ok()?;
    if count > MAX_MOXEL_LINE_TABLE_ENTRIES || entries.len() != count * 3 + 1 {
        return None;
    }
    let mut lines = Vec::with_capacity(count);
    for entry in entries.get(1..)?.chunks_exact(3) {
        if entry.first()?.trim() != "1" || entry.get(2)?.trim() != "0" {
            return None;
        }
        let descriptor = split_1c_braced_fields(entry.get(1)?, 0)?;
        if descriptor.len() != 8
            || descriptor.first()?.trim() != "4"
            || descriptor.get(1)?.trim() != "0"
            || descriptor.get(2)?.trim() != "{0}"
            || !matches!(descriptor.get(7)?.trim(), "0" | "1")
        {
            return None;
        }
        let width = descriptor.get(4)?.trim().parse::<usize>().ok()?;
        if width > MAX_MOXEL_LINE_WIDTH {
            return None;
        }
        // Member 5 is read as a number and not interpreted. It held `0` in
        // every 1С:УТ 11.5.27.75 descriptor, which is where the literal `0`
        // this used to demand came from; ERP УХ 3.2.12.6 disagrees. Seven
        // `ChartsOfCharacteristicTypes/ВидыКонтроляДокументов` templates store
        // `{4,0,{0},1,1,3,f527dc88-…,0}` as their first descriptor, and the
        // platform publishes it as the same `Solid`/`1` cell line every other
        // `1`/`1` descriptor publishes - the member changes nothing about the
        // element. Demanding the literal refused the whole table over it and
        // sent those documents down the reconstruction path, which lost the
        // third line and renumbered every border reference.
        descriptor.get(5)?.trim().parse::<i64>().ok()?;
        let kind = descriptor.get(6)?.trim();
        // A table can carry an empty placeholder slot: kind nil, style `0`,
        // width `0`. It names no line kind because it names no line -- nothing
        // cites it, and the platform publishes it nowhere -- but refusing it
        // refused the whole table, which sent the document down the
        // reconstruction path and cost it every line its formats do cite.
        //
        // Evidence, ERP УХ 3.3.3.3 `DataProcessors/
        // РасшифровкаРассчитанныхЗначений/Templates/МакетРасшифровкиУсловийОплаты`:
        // its eight-slot table stores `{4,0,{0},0,0,0,00000000-…,0}` at slot 6
        // among seven ordinary cell descriptors, and the platform publishes
        // four lines -- `Solid`, `Double`, `None` and `Dotted`, all width 1 --
        // which are exactly the four cell descriptors its formats cite.
        if kind == MOXEL_NIL_LINE_KIND
            && descriptor[3].trim() == "0"
            && width == 0
            && descriptor[7].trim() == "0"
        {
            lines.push(MoxelLine::UNSTYLED);
            continue;
        }
        let line_type = match kind {
            MOXEL_CELL_LINE_KIND => "v8ui:SpreadsheetDocumentCellLineType",
            MOXEL_DRAWING_LINE_KIND => "v8ui:SpreadsheetDocumentDrawingLineType",
            _ => return None,
        };
        let style = match (kind, descriptor.get(3)?.trim()) {
            (MOXEL_CELL_LINE_KIND, "0") => "None",
            (MOXEL_CELL_LINE_KIND, "1") => "Solid",
            (MOXEL_CELL_LINE_KIND, "2") => "Dotted",
            (MOXEL_CELL_LINE_KIND, "3") => "Double",
            (MOXEL_CELL_LINE_KIND, "4") => "ThinDashed",
            (MOXEL_CELL_LINE_KIND, "5") => "ThickDashed",
            (MOXEL_CELL_LINE_KIND, "6") => "LargeDashed",
            (MOXEL_DRAWING_LINE_KIND, "0") => MOXEL_DRAWING_LINE_STYLES[0],
            (MOXEL_DRAWING_LINE_KIND, code) => {
                *MOXEL_DRAWING_LINE_STYLES.get(parse_moxel_canonical_positive_count(code)?)?
            }
            _ => return None,
        };
        lines.push(MoxelLine {
            gap: descriptor[7].trim() == "1",
            style,
            line_type,
            width,
        });
    }
    Some(lines)
}

/// A line table that does not cover every reference the format table makes is
/// not the table those formats were written against.
///
/// Native bodies never disagree here: in all 604 spreadsheet templates the
/// referenced slots are exactly `0..count`. Bodies this project packs itself
/// still carry their lines in the legacy palette slot, so the check routes
/// them back to the reconstruction path instead of dropping their lines.
fn moxel_line_table_covers_references(lines: &[MoxelLine], formats: &[MoxelFormat]) -> bool {
    moxel_used_line_indexes(formats)
        .iter()
        .all(|line_index| *line_index < lines.len())
}

fn parse_moxel_lines_with_raw_spans(
    fields: &[&str],
    raw_spans: &[(&str, usize, usize)],
    formats: &[MoxelFormat],
    shift_default_line_styles: bool,
) -> Vec<ResolvedMoxelLine> {
    let used_indexes = moxel_used_line_indexes(formats);
    if used_indexes.is_empty() {
        return Vec::new();
    }
    let uses_drawing_line = formats.iter().any(|format| format.drawing_border.is_some());
    let uses_cell_line = formats.iter().any(|format| {
        format.border.is_some()
            || format.left_border.is_some()
            || format.top_border.is_some()
            || format.right_border.is_some()
            || format.bottom_border.is_some()
    });
    let has_thin_dashed_default_line_palette = has_moxel_thin_dashed_default_line_palette(fields);
    let mut lines = fields
        .iter()
        .enumerate()
        .filter_map(|(raw_entry_index, field)| {
            parse_moxel_line(field).map(|line| (raw_entry_index, field.len(), line))
        })
        .enumerate()
        .map(
            |(line_entry_index, (raw_entry_index, raw_len, line))| ResolvedMoxelLine {
                line,
                raw_parents: vec![MoxelRawLineParent {
                    raw_entry_index,
                    line_entry_index,
                    span_start: raw_spans
                        .get(raw_entry_index)
                        .map(|(_, start, _)| *start)
                        .unwrap_or(0),
                    span_end: raw_spans
                        .get(raw_entry_index)
                        .map(|(_, _, end)| *end)
                        .unwrap_or(raw_len),
                }],
                transformations: Vec::new(),
                format_support: Vec::new(),
                ambiguous: false,
                fail_closed: false,
            },
        )
        .collect::<Vec<_>>();
    if uses_drawing_line
        && !uses_cell_line
        && used_indexes.len() == 1
        && let Some(source_index) = used_indexes.iter().next().copied()
        && let Some(source) = lines.get(source_index)
    {
        return finalize_moxel_line_slots(
            vec![resolved_moxel_line_from_parents(
                std::slice::from_ref(source),
                MoxelLine {
                    gap: source.gap,
                    style: source.style,
                    line_type: "v8ui:SpreadsheetDocumentDrawingLineType",
                    width: source.width,
                },
                MoxelLineTransformation::DrawingOnlySelectedSource { source_index },
            )],
            formats,
        );
    }
    if lines.len() > 3
        && lines.first().is_some_and(|line| line.style == "None")
        && lines.get(1).is_some_and(|line| line.style == "Solid")
        && lines.get(2).is_some_and(|line| line.style == "Dotted")
    {
        let discarded = lines.split_off(3);
        if !discarded.is_empty() {
            for line in &mut lines {
                line.transformations
                    .push(MoxelLineTransformation::Truncated {
                        reason: "default palette tail after None/Solid/Dotted",
                    });
            }
        }
    }
    let expected_line_slots =
        expected_moxel_line_slots(&used_indexes, uses_drawing_line, shift_default_line_styles);
    if expected_line_slots > 0
        && lines.len() > expected_line_slots
        && !(lines.len() == 3
            && lines.first().is_some_and(|line| line.style == "None")
            && lines.get(1).is_some_and(|line| line.style == "Solid")
            && lines.get(2).is_some_and(|line| line.style == "Dotted"))
    {
        let discarded = lines.split_off(expected_line_slots);
        if !discarded.is_empty() {
            for line in &mut lines {
                line.transformations
                    .push(MoxelLineTransformation::Truncated {
                        reason: "unused raw palette tail",
                    });
            }
        }
    }
    if lines.len() == 2
        && lines.first().is_some_and(|line| line.style == "None")
        && lines.get(1).is_some_and(|line| line.style == "Solid")
        && used_indexes.len() == 4
        && used_indexes.contains(&0)
        && used_indexes.contains(&1)
        && used_indexes.contains(&2)
        && used_indexes.contains(&3)
    {
        return finalize_moxel_line_slots(
            vec![
                resolved_moxel_line_from_parents(
                    &lines[0..1],
                    MoxelLine {
                        gap: false,
                        style: "None",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "None/Solid expanded to four cell defaults",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[1..2],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 3,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "None/Solid expanded to four cell defaults",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[0..2],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 2,
                    },
                    MoxelLineTransformation::Synthesized {
                        reason: "None/Solid expanded to four cell defaults",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[0..2],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::Synthesized {
                        reason: "None/Solid expanded to four cell defaults",
                    },
                ),
            ],
            formats,
        );
    }
    if uses_drawing_line
        && lines.len() >= 3
        && lines.first().is_some_and(|line| line.style == "None")
        && lines.get(1).is_some_and(|line| line.style == "Solid")
        && lines.get(2).is_some_and(|line| line.style == "Dotted")
        && used_indexes.len() == 4
        && used_indexes.contains(&0)
        && used_indexes.contains(&1)
        && used_indexes.contains(&2)
        && used_indexes.contains(&3)
    {
        if has_thin_dashed_default_line_palette {
            return finalize_moxel_line_slots(
                vec![
                    resolved_moxel_line_from_parents(
                        &lines[0..3],
                        MoxelLine {
                            gap: false,
                            style: "ThinDashed",
                            line_type: "v8ui:SpreadsheetDocumentCellLineType",
                            width: 1,
                        },
                        MoxelLineTransformation::Synthesized {
                            reason: "thin dashed drawing palette",
                        },
                    ),
                    resolved_moxel_line_from_parents(
                        &lines[0..3],
                        MoxelLine {
                            gap: false,
                            style: "None",
                            line_type: "v8ui:SpreadsheetDocumentCellLineType",
                            width: 0,
                        },
                        MoxelLineTransformation::Synthesized {
                            reason: "thin dashed drawing palette",
                        },
                    ),
                    resolved_moxel_line_from_parents(
                        &lines[0..3],
                        MoxelLine {
                            gap: false,
                            style: "Solid",
                            line_type: "v8ui:SpreadsheetDocumentCellLineType",
                            width: 2,
                        },
                        MoxelLineTransformation::DefaultShift {
                            reason: "thin dashed drawing palette",
                        },
                    ),
                    resolved_moxel_line_from_parents(
                        &lines[0..3],
                        MoxelLine {
                            gap: false,
                            style: "None",
                            line_type: "v8ui:SpreadsheetDocumentDrawingLineType",
                            width: 1,
                        },
                        MoxelLineTransformation::Synthesized {
                            reason: "thin dashed drawing palette",
                        },
                    ),
                ],
                formats,
            );
        }
        return finalize_moxel_line_slots(
            vec![
                resolved_moxel_line_from_parents(
                    &lines[0..3],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "drawing palette defaults",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[0..3],
                    MoxelLine {
                        gap: false,
                        style: "None",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "drawing palette defaults",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[0..3],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 2,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "drawing palette defaults",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[0..3],
                    MoxelLine {
                        gap: false,
                        style: "None",
                        line_type: "v8ui:SpreadsheetDocumentDrawingLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::Synthesized {
                        reason: "drawing palette defaults",
                    },
                ),
            ],
            formats,
        );
    }
    if uses_drawing_line
        && lines.len() >= 2
        && lines.first().is_some_and(|line| line.style == "None")
        && lines.get(1).is_some_and(|line| line.style == "Solid")
    {
        return finalize_moxel_line_slots(
            vec![
                resolved_moxel_line_from_parents(
                    &lines[0..1],
                    MoxelLine {
                        gap: false,
                        style: "None",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "drawing palette cell default",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[1..2],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "drawing palette cell default",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[0..2],
                    MoxelLine {
                        gap: false,
                        style: "None",
                        line_type: "v8ui:SpreadsheetDocumentDrawingLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::Synthesized {
                        reason: "drawing palette line default",
                    },
                ),
            ],
            formats,
        );
    }
    if lines.len() >= 3
        && lines.first().is_some_and(|line| line.style == "None")
        && lines.get(1).is_some_and(|line| line.style == "Solid")
        && lines.get(2).is_some_and(|line| line.style == "Dotted")
        && shift_default_line_styles
        && used_indexes.len() == 2
        && used_indexes.contains(&0)
        && used_indexes.contains(&1)
    {
        return finalize_moxel_line_slots(
            vec![
                resolved_moxel_line_from_parents(
                    &lines[1..2],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "three-entry default shift",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[2..3],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 2,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "three-entry default shift",
                    },
                ),
            ],
            formats,
        );
    }
    if lines.len() >= 2
        && lines.first().is_some_and(|line| line.style == "None")
        && lines.get(1).is_some_and(|line| line.style == "Solid")
        && shift_default_line_styles
        && used_indexes.len() == 3
        && used_indexes.contains(&0)
        && used_indexes.contains(&1)
        && used_indexes.contains(&2)
    {
        return finalize_moxel_line_slots(
            vec![
                resolved_moxel_line_from_parents(
                    &lines[0..1],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "two-entry default shift",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[1..2],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 2,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "two-entry default shift",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[0..2],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 3,
                    },
                    MoxelLineTransformation::Synthesized {
                        reason: "two-entry default shift",
                    },
                ),
            ],
            formats,
        );
    }
    if lines.len() >= 2
        && lines.first().is_some_and(|line| line.style == "None")
        && lines.get(1).is_some_and(|line| line.style == "Solid")
        && !shift_default_line_styles
        && used_indexes.len() == 3
        && used_indexes.contains(&0)
        && used_indexes.contains(&1)
        && used_indexes.contains(&2)
    {
        return finalize_moxel_line_slots(
            vec![
                resolved_moxel_line_from_parents(
                    &lines[0..2],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 2,
                    },
                    MoxelLineTransformation::Synthesized {
                        reason: "unshifted two-entry defaults",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[0..2],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::Synthesized {
                        reason: "unshifted two-entry defaults",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[0..2],
                    MoxelLine {
                        gap: false,
                        style: "None",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 0,
                    },
                    MoxelLineTransformation::Synthesized {
                        reason: "unshifted two-entry defaults",
                    },
                ),
            ],
            formats,
        );
    }
    if lines.len() >= 2
        && lines.first().is_some_and(|line| line.style == "None")
        && lines.get(1).is_some_and(|line| line.style == "Solid")
        && shift_default_line_styles
        && used_indexes.len() == 2
        && used_indexes.contains(&0)
        && used_indexes.contains(&1)
    {
        return finalize_moxel_line_slots(
            vec![
                resolved_moxel_line_from_parents(
                    &lines[0..1],
                    MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "two-line default shift",
                    },
                ),
                resolved_moxel_line_from_parents(
                    &lines[1..2],
                    MoxelLine {
                        gap: false,
                        style: "Dotted",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    MoxelLineTransformation::DefaultShift {
                        reason: "two-line default shift",
                    },
                ),
            ],
            formats,
        );
    }
    if lines.len() >= 2
        && lines.first().is_some_and(|line| line.style == "None")
        && lines.get(1).is_some_and(|line| line.style == "Solid")
        && used_indexes.len() == 1
        && used_indexes.contains(&0)
    {
        return finalize_moxel_line_slots(
            vec![resolved_moxel_line_from_parents(
                &lines[0..1],
                MoxelLine {
                    gap: false,
                    style: "Solid",
                    line_type: "v8ui:SpreadsheetDocumentCellLineType",
                    width: 1,
                },
                MoxelLineTransformation::DefaultShift {
                    reason: "single default line",
                },
            )],
            formats,
        );
    }
    if !lines.is_empty() {
        return finalize_moxel_line_slots(lines, formats);
    }
    finalize_moxel_line_slots(
        vec![ResolvedMoxelLine {
            line: MoxelLine {
                gap: false,
                style: "Solid",
                line_type: "v8ui:SpreadsheetDocumentCellLineType",
                width: 1,
            },
            raw_parents: Vec::new(),
            transformations: vec![MoxelLineTransformation::Synthesized {
                reason: "missing raw palette",
            }],
            format_support: Vec::new(),
            ambiguous: true,
            fail_closed: true,
        }],
        formats,
    )
}

fn moxel_line_format_support(
    formats: &[MoxelFormat],
    line_index: usize,
) -> Vec<MoxelLineFormatSupport> {
    let mut support = Vec::new();
    for (format_index, format) in formats.iter().enumerate() {
        for (value, border_slot) in [
            (format.border, MoxelLineBorderSlot::Border),
            (format.left_border, MoxelLineBorderSlot::Left),
            (format.top_border, MoxelLineBorderSlot::Top),
            (format.right_border, MoxelLineBorderSlot::Right),
            (format.bottom_border, MoxelLineBorderSlot::Bottom),
            (format.drawing_border, MoxelLineBorderSlot::Drawing),
        ] {
            if value == Some(line_index) {
                support.push(MoxelLineFormatSupport {
                    format_index,
                    border_slot,
                });
            }
        }
    }
    support
}

/// The platform serializes the line palette as a count-prefixed table. This
/// four-slot variant contains three style identifiers and the Gray web color.
/// The count prefix is significant because the same style identifiers can
/// occur as unrelated top-level style references.
fn has_moxel_thin_dashed_default_line_palette(fields: &[&str]) -> bool {
    fields.windows(5).any(|window| {
        window[0].trim() == "4"
            && moxel_style_slot_marker(window[1]) == Some(("3", "-1"))
            && moxel_style_slot_marker(window[2]) == Some(("3", "-3"))
            && moxel_style_slot_marker(window[3]) == Some(("2", "52"))
            && moxel_style_slot_marker(window[4]) == Some(("3", "-10"))
    })
}

fn moxel_style_slot_marker(text: &str) -> Option<(&str, &str)> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 3 || fields.first()?.trim() != "3" {
        return None;
    }
    let payload = split_1c_braced_fields(fields.get(2)?, 0)?;
    if payload.len() != 1 {
        return None;
    }
    Some((fields.get(1)?.trim(), payload.first()?.trim()))
}

pub fn expected_moxel_line_slots(
    used_indexes: &BTreeSet<usize>,
    uses_drawing_line: bool,
    shift_default_line_styles: bool,
) -> usize {
    let mut expected = used_indexes
        .iter()
        .next_back()
        .copied()
        .map(|index| index + 1)
        .unwrap_or(0);
    if used_indexes.len() == 1 && used_indexes.contains(&0) {
        expected = expected.max(2);
    }
    if shift_default_line_styles
        && used_indexes.len() == 2
        && used_indexes.contains(&0)
        && used_indexes.contains(&1)
    {
        expected = expected.max(3);
    }
    if uses_drawing_line {
        expected = expected.max(3);
    }
    expected
}

pub fn moxel_used_line_indexes(formats: &[MoxelFormat]) -> BTreeSet<usize> {
    let mut indexes = BTreeSet::new();
    for format in formats {
        for index in [
            format.border,
            format.left_border,
            format.top_border,
            format.right_border,
            format.bottom_border,
            format.drawing_border,
        ]
        .into_iter()
        .flatten()
        {
            indexes.insert(index);
        }
    }
    indexes
}

/// Drops any line-table entry no format actually cites, returning the map
/// from stored index to published index for the callers that must move with
/// it. `None` means every entry is cited, so nothing needs remapping - the
/// stored table already publishes as-is in that case (see below).
///
/// Evidence (ERP UH `Web_Service`): the document's own line table
/// (`parse_moxel_line_table`) sometimes carries an entry no format cites at
/// all, and the platform drops exactly that entry rather than publish it -
/// `ОстаткиИОбороты` declares five entries, cites four, and publishes those
/// four in their *citation* order, which for `КарточкаСчета`'s five entries,
/// four cited, differs from stored order (`[Solid/1, Solid/2, None/1,
/// Dotted/1, None/2]` stored, `[Solid/2, Solid/1, None/2, None/1]`
/// published - `КарточкаСчета`'s first format to cite a line names stored
/// index 1 before 0). Scanning `formats` in pool order and, within a format,
/// its members in `border, left, top, right, bottom, drawing` order (the
/// same order `moxel_used_line_indexes` reads) and keeping each cited raw
/// index the first time it appears reproduces both documents.
///
/// Citation order only has evidence for the entries a table *drops*, though:
/// SSL demo 3.1.12.297's `_ДемоРеализацияТоваров/.../ПФ_MXL_РеализацияТоваров`
/// cites both of its two stored entries, and publishes them in stored order,
/// not citation order (its first citation names index 1 before 0, same
/// shape as `КарточкаСчета`'s swap, but here reordering breaks a document
/// the un-reordered reader already matched byte for byte). So a table with
/// full coverage is left exactly as stored; only a table that drops an
/// uncited entry reorders the survivors by citation. The 1С:УТ evidence this
/// table's doc comment records (604 documents, 0 count mismatches) never
/// exercised either branch beyond "full coverage, stored order" - every
/// entry there was both cited and already stored in citation order too.
fn compact_moxel_line_table(
    lines: Vec<MoxelLine>,
    formats: &[MoxelFormat],
) -> (Vec<MoxelLine>, Option<BTreeMap<usize, usize>>) {
    let full_coverage = moxel_used_line_indexes(formats).len() == lines.len();
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    for format in formats {
        for value in [
            format.border,
            format.left_border,
            format.top_border,
            format.right_border,
            format.bottom_border,
            format.drawing_border,
        ] {
            if let Some(index) = value
                && seen.insert(index)
            {
                order.push(index);
            }
        }
    }
    // A table every entry is cited from publishes in its own stored order
    // unchanged - re-measured against the SSL demo corpus's own two-entry
    // tables (and two 1С:УТ documents of the same shape), where reordering by
    // citation instead flipped `width="1"`/`"2"` and every dependent border
    // reference. All four share one signature: their first *stored* entry is
    // not the first entry any format *cites* (`order[0] != 0`).
    //
    // That signature fails to cover every full-coverage table, though: ERP
    // UH's `ОтчетПоПроводкам` (`Web_Service`/`MDM_Management`) has five
    // stored entries, cites all five, and its first citation names stored
    // index 0 first - same shape as the SSL/УТ documents above on that one
    // axis - but the platform still does not publish it in stored order; it
    // publishes `[0, 2, 1, 4, 3]`, exactly this function's own citation-order
    // scan. So "first stored entry is first cited" (`order[0] == 0`), not
    // coverage, is the axis that splits the two groups: full coverage keeps
    // stored order only when that first-citation anchor fails to hold.
    if full_coverage && (order.first() != Some(&0) || order.iter().copied().eq(0..lines.len())) {
        return (lines, None);
    }
    let mut remap = BTreeMap::new();
    let mut kept = Vec::with_capacity(order.len());
    for old_index in order {
        if let Some(line) = lines.get(old_index) {
            remap.insert(old_index, kept.len());
            kept.push(line.clone());
        }
    }
    (kept, Some(remap))
}

fn remap_moxel_format_line_refs(format: &mut MoxelFormat, remap: &BTreeMap<usize, usize>) {
    for slot in [
        &mut format.border,
        &mut format.left_border,
        &mut format.top_border,
        &mut format.right_border,
        &mut format.bottom_border,
        &mut format.drawing_border,
    ] {
        if let Some(index) = slot
            && let Some(mapped) = remap.get(index)
        {
            *index = *mapped;
        }
    }
}

pub fn parse_moxel_pictures(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> Vec<MoxelPicture> {
    parse_moxel_pictures_with_standard_names(fields, object_refs, |_| None)
}

fn parse_moxel_pictures_with_standard_names(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
    standard_picture_name: fn(&str) -> Option<&'static str>,
) -> Vec<MoxelPicture> {
    let shapes = root_shapes(fields);
    for index in 0..fields.len() {
        let count = match shapes
            .as_deref()
            .map(|shapes| shapes.shapes[index].scalar_usize())
        {
            Some(Err(())) => continue,
            Some(Ok(Some(count))) => count,
            Some(Ok(None)) | None => {
                let Some(count) = fields
                    .get(index)
                    .and_then(|field| field.trim().parse::<usize>().ok())
                else {
                    continue;
                };
                count
            }
        };
        if count == 0 || count > 512 || index + count >= fields.len() {
            continue;
        }
        // Every picture record leads with `4` and reaches its transparency
        // member.
        if let Some(shapes) = shapes.as_deref()
            && !shapes.shapes[index + 1..=index + count]
                .iter()
                .all(|shape| {
                    shape.leads_with(4) && shape.len as usize > MOXEL_PICTURE_TRANSPARENCY_FIELD
                })
        {
            continue;
        }
        let mut pictures = Vec::with_capacity(count);
        for (picture_index, field) in fields[index + 1..=index + count].iter().enumerate() {
            let Some(mut picture) =
                parse_moxel_picture_with_standard_names(field, object_refs, standard_picture_name)
            else {
                pictures.clear();
                break;
            };
            picture.index = picture_index;
            pictures.push(picture);
        }
        if pictures.len() == count {
            return pictures;
        }
    }
    Vec::new()
}

/// Position of the transparency member inside a picture record.
const MOXEL_PICTURE_TRANSPARENCY_FIELD: usize = 6;

pub fn parse_moxel_picture(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<MoxelPicture> {
    parse_moxel_picture_with_standard_names(text, object_refs, |_| None)
}

fn parse_moxel_picture_with_standard_names(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    standard_picture_name: fn(&str) -> Option<&'static str>,
) -> Option<MoxelPicture> {
    let fields = split_1c_braced_fields(text, 0)?;
    // The older spreadsheets (root revisions 8/9) store the record one member
    // shorter under the leading `3` (`{3,0,{0},"",-1,-1,1,0}`), every member
    // up to the transparency flag at the same position.
    match fields.first()?.trim() {
        "4" => {}
        "3" if fields.len() == 8 => {}
        _ => return None,
    }
    // A picture record always reaches its transparency member, so a shorter
    // `{4,...}` is some other record wearing the same leading token - which is
    // how `СверткаИнформационнойБазы/.../МакетОграниченияСвертки` published a
    // `<picture/>` for a `{4,35,{"U"}}` the platform does not publish at all.
    if fields.len() <= MOXEL_PICTURE_TRANSPARENCY_FIELD {
        return None;
    }
    // The record's own shape decides whether it is a picture at all: member 2
    // is the picture's reference record and is always a braced list, member 3
    // is its stored name and is always a quoted string, and members 4 and 5 are
    // its stored size pair and are always integers. Without that walk any
    // `{4, …}` record long enough was taken for a picture, and 28 ERP УХ
    // 3.2.12.6 templates published an empty `<picture><index>0</index>
    // <picture/></picture>` for records like `{4,0,<uuid>,4,0,17,1,18,…}` that
    // the platform publishes nothing for. Measured over 58 templates -- the 28
    // that publish no picture and 30 that publish 134 between them -- the walk
    // reproduces the platform's `<picture>` count exactly, with no exception.
    if split_1c_braced_fields(fields.get(2)?, 0).is_none()
        || parse_1c_string(fields.get(3)?).is_none()
        || fields.get(4)?.trim().parse::<i64>().is_err()
        || fields.get(5)?.trim().parse::<i64>().is_err()
    {
        return None;
    }
    let ref_name = fields
        .get(2)
        .and_then(|field| split_1c_braced_fields(field, 0))
        .and_then(|picture_ref| {
            // The platform's own icons are stored by a negative code; the
            // vocabulary answers the name the XML spells for every measured
            // code, so a code the table does not know is not renamed.
            let first = picture_ref.first().map(|field| field.trim());
            if let Some(code) = first
                .and_then(|field| field.parse::<i64>().ok())
                .filter(|code| *code < 0)
            {
                return ibcmd_1c_vocab::picture_name(code).map(|name| format!("v8ui:{name}"));
            }
            if first != Some("0") {
                return None;
            }
            let uuid = parse_uuid_field(picture_ref.get(1)?.trim())?;
            match uuid.as_str() {
                STD_PICTURE_INFORMATION_UUID => return Some("v8ui:Information".to_string()),
                STD_PICTURE_SAVE_FILE_UUID => return Some("v8ui:SaveFile".to_string()),
                _ => {}
            }
            object_refs
                .get(&uuid)
                .and_then(|reference| reference.strip_prefix("CommonPicture."))
                .or_else(|| standard_picture_name(&uuid)?.strip_prefix("StdPicture."))
                .map(|name| format!("v8ui:{name}"))
        });
    let payload = fields
        .iter()
        .find_map(|field| extract_base64_payload(field))
        .map(normalize_moxel_picture_payload);
    Some(MoxelPicture {
        index: fields.get(1)?.trim().parse::<usize>().ok()?,
        ref_name,
        payload,
        transparency: fields
            .get(MOXEL_PICTURE_TRANSPARENCY_FIELD)
            .and_then(|field| field.trim().parse::<usize>().ok())
            .unwrap_or(0),
        // See `MoxelPicture::transparent_pixel`. The walk above already
        // required both members to parse as integers.
        transparent_pixel: fields
            .get(4)
            .and_then(|field| field.trim().parse::<i64>().ok())
            .zip(
                fields
                    .get(5)
                    .and_then(|field| field.trim().parse::<i64>().ok()),
            )
            .filter(|(x, y)| *x >= 0 && *y >= 0),
    })
}

pub fn normalize_moxel_picture_payload(payload: &str) -> String {
    let has_trailing_line_break = payload.ends_with('\n') || payload.ends_with('\r');
    let mut normalized = payload
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\r\n");
    if has_trailing_line_break && !normalized.is_empty() {
        normalized.push_str("\r\n");
    }
    normalized
}

/// `<zOrder>` is not stored in the drawing record - the fourteen fields are
/// fully accounted for by format, kind, geometry, id, and the kind-specific
/// tail - it is the drawing's own position in the sequence.  Evidence (native
/// 1С:УТ 11.5.27.75, all 1428 `Templates/*/Ext/Template.xml`): 271 documents
/// publish 695 drawings and every one of them writes its 1-based ordinal, with
/// no gaps and no repeats, while the `<id>` beside it skips freely (3, 4, 5, 6,
/// 7, 10, 11 ... in `CommonTemplates/ОшибкиОтчетовСПАРКРиски`).
pub fn parse_moxel_drawings(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> Vec<MoxelDrawing> {
    let shapes = root_shapes(fields);
    let mut drawings = Vec::new();
    for (index, field) in fields.iter().enumerate() {
        // A drawing record holds twelve, thirteen (nil-UUID Object) or fourteen fields.
        if !root_shape_allows(shapes.as_deref(), index, |shape| {
            matches!(shape.len, 12..=14)
        }) {
            continue;
        }
        let Some(mut drawing) = parse_moxel_drawing(field, object_refs) else {
            continue;
        };
        drawing.z_order = drawings.len() + 1;
        drawings.push(drawing);
    }
    drawings
}

/// The first root field that carries a drawing's whole head but cannot be
/// decoded.
///
/// `parse_moxel_drawings` skips every record it cannot parse, which is right
/// for a field that merely happens to hold twelve members; a field that carries
/// the complete drawing head is a drawing, and dropping it silently loses a
/// shape from the exported document. The platform's `Макеты/Макет1`
/// (8.3.27.2214) exposed six such losses at once -- `Ellipse`, `Chart`,
/// `GanttChart`, `PivotChart`, `Dendrogram` and `GeographicalSchema` -- while
/// the export reported success.
const MOXEL_OBJECT_DRAWING_TYPE_UUID: &str = "621e95f1-064f-11d4-9400-008048da11f9";
const MOXEL_CHART_TYPE_UUID: &str = "a8b97779-1a4b-4059-b09c-807f86d2a461";
const MOXEL_GANTT_CHART_TYPE_UUID: &str = "e5fdc112-5c84-4a16-9728-72b85692b6e2";
const MOXEL_NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";

fn moxel_chart_payload_fields(text: &str) -> Option<BracedFields<'_>> {
    let payload = split_1c_braced_fields(text, 0)?;
    if payload.len() != 2 || compact_moxel_chart_token(payload.first()?) != "{11}" {
        return None;
    }
    split_1c_braced_fields(payload.get(1).copied()?, 0)
}

fn extract_moxel_chart_version_token(payload_text: &str) -> Option<&str> {
    let data = moxel_chart_payload_fields(payload_text)?;
    let ver = data.first()?.trim();
    (!ver.is_empty() && ver.bytes().all(|b| b.is_ascii_digit())).then_some(ver)
}

fn describe_undecodable_moxel_drawing(parts: &[&str], field: &str, chart_stage: &str) -> String {
    let snippet = || field.chars().take(96).collect::<String>();
    let kind_code = parts.get(1).map(|v| v.trim());
    if parts.len() == 14 && kind_code == Some("10") {
        let type_uuid = parts.get(11).map(|v| v.trim()).unwrap_or("");
        let payload = parts.get(12).copied().unwrap_or("");
        if type_uuid.eq_ignore_ascii_case(MOXEL_CHART_TYPE_UUID) {
            return match extract_moxel_chart_version_token(payload) {
                Some(ver) => format!("chart version {ver}: {chart_stage}"),
                None => format!("chart: {chart_stage}"),
            };
        }
        if type_uuid.eq_ignore_ascii_case(MOXEL_GANTT_CHART_TYPE_UUID)
            && let Some(wrapped) = split_1c_braced_fields(payload, 0)
            && wrapped.len() == 1
            && let Some(gantt_fields) = split_1c_braced_fields(wrapped[0], 0)
            && let Some(gantt_ver) = gantt_fields.first().map(|v| v.trim())
            && !gantt_ver.is_empty()
            && gantt_ver.bytes().all(|b| b.is_ascii_digit())
        {
            if matches!(gantt_ver, "18" | "19" | "20")
                && let Err(error) = ibcmd_schema::gantt::GanttTail::read(&gantt_fields)
            {
                return error;
            }
            let snippet = snippet();
            let nested_ver = gantt_fields
                .get(1)
                .and_then(|chart_slot| split_1c_braced_fields(chart_slot, 0))
                .filter(|triple| triple.len() == 3 && triple[0].trim() == "0")
                .and_then(|triple| {
                    let data = split_1c_braced_fields(triple[2], 0)?;
                    let ver = data.first()?.trim();
                    (!ver.is_empty() && ver.bytes().all(|b| b.is_ascii_digit())).then_some(ver)
                });
            return match nested_ver {
                Some(chart_ver) => {
                    format!(
                        "gantt chart version {gantt_ver} (chart version {chart_ver}): {snippet}"
                    )
                }
                None => format!("gantt chart version {gantt_ver}: {snippet}"),
            };
        }
    }
    let snippet = snippet();
    if kind_code == Some("4")
        && let Some(type_uuid) = parts.get(11).map(|v| v.trim())
    {
        return format!("object drawing type {type_uuid}: {snippet}");
    }
    snippet
}

fn moxel_undecodable_drawing(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    for field in fields {
        let Some(parts) = split_1c_braced_fields(field, 0) else {
            continue;
        };
        if !moxel_drawing_head(&parts) {
            continue;
        }
        let mut chart_stage = Cow::Borrowed("drawing");
        if parse_moxel_drawing_fields(&parts, object_refs, &mut chart_stage).is_none() {
            return Some(describe_undecodable_moxel_drawing(
                &parts,
                field,
                &chart_stage,
            ));
        }
    }
    None
}

/// Whether a record carries a drawing's own head: the member record, the eight
/// arithmetic geometry slots and the id.
///
/// A cell note is the same record grammar under kind 6, but the platform
/// publishes it as a note rather than as a `<drawing>`, so it is not a loss.
fn moxel_drawing_head(parts: &[&str]) -> bool {
    let valid_arity = matches!(parts.len(), 12 | 14)
        || (parts.len() == 13 && parts.get(1).map(|value| value.trim()) == Some("4"));
    if !valid_arity {
        return false;
    }
    if parse_moxel_drawing_format_record(parts.first().copied().unwrap_or("")).is_none() {
        return false;
    }
    let geometry = (2..10).all(|index| {
        parts
            .get(index)
            .is_some_and(|value| value.trim().parse::<i32>().is_ok())
    });
    if !geometry {
        return false;
    }
    if parts
        .get(10)
        .is_none_or(|value| value.trim().parse::<usize>().is_err())
    {
        return false;
    }
    !(parts.len() == 14 && parts.get(1).map(|value| value.trim()) == Some("6"))
}

/// Members the drawing's leading record may carry, keyed by the mask bit that
/// selects them.  The record is the same `{mask, index, ...values}` grammar the
/// cell record uses, so the slots appear in ascending bit order and the mask is
/// the only thing that says how many there are.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 spreadsheet documents, 695
/// drawings): the observed masks are 0 (597 records, no member), 8 (15), 16
/// (65), 24 (9) and 26 (9), and each one accounts for the record's arity
/// exactly - bit 1 and bit 3 take one slot each, bit 4 takes two.  The old code
/// required the mask to be literally `0` with arity 2, which refused all 98
/// records that carry a member.
const MOXEL_DRAWING_MEMBER_VALUE: usize = 1 << 1;
const MOXEL_DRAWING_MEMBER_DETAIL_PARAMETER: usize = 1 << 3;
const MOXEL_DRAWING_MEMBER_LOCALIZED: usize = 1 << 4;
const MOXEL_DRAWING_MEMBER_MASK: usize = MOXEL_DRAWING_MEMBER_VALUE
    | MOXEL_DRAWING_MEMBER_DETAIL_PARAMETER
    | MOXEL_DRAWING_MEMBER_LOCALIZED;

/// The drawing's leading record: `{mask, formatIndex, ...members}`.
fn parse_moxel_drawing_format_record(text: &str) -> Option<(usize, MoxelDrawingMembers)> {
    let fields = split_1c_braced_fields(text, 0)?;
    let mask = fields.first()?.trim().parse::<usize>().ok()?;
    if mask & !MOXEL_DRAWING_MEMBER_MASK != 0 {
        return None;
    }
    let format_index = fields.get(1)?.trim().parse::<usize>().ok()?;
    let mut members = MoxelDrawingMembers::default();
    let mut cursor = 2usize;
    if mask & MOXEL_DRAWING_MEMBER_VALUE != 0 {
        // A typed value; only the string tag `S` is observed (9 records).
        let value = split_1c_braced_fields(fields.get(cursor)?, 0)?;
        if value.len() != 2 || parse_1c_string(value.first()?)?.as_str() != "S" {
            return None;
        }
        members.value = Some(parse_1c_string(value.get(1)?)?);
        cursor += 1;
    }
    if mask & MOXEL_DRAWING_MEMBER_DETAIL_PARAMETER != 0 {
        members.detail_parameter = Some(parse_1c_string(fields.get(cursor)?)?);
        cursor += 1;
    }
    if mask & MOXEL_DRAWING_MEMBER_LOCALIZED != 0 {
        // The same container the cell record uses: an empty language identifier
        // on the leading item marks a parameter name (always the sole item);
        // a non-empty one opens a localized text list, every declared
        // language included.
        let localized = parse_moxel_localized_cell_value(fields.get(cursor)?)?;
        match localized.first() {
            Some(first) if first.lang.is_empty() => {
                members.parameter = Some(first.content.clone());
            }
            Some(_) => {
                members.text = localized;
                members.text_present = true;
            }
            // A declared container with no language in it is still the text
            // member -- see `MoxelDrawingMembers::text_present`.
            None => members.text_present = true,
        }
        cursor += 1;
        // One more slot may follow the container, and the record's own length
        // is what says whether it does. Of the 79 paired drawings whose mask
        // sets bit 4, 76 carry a trailing `"0"` here and three do not --
        // `Reports/РегламентированныйОтчетЕдиныйНалогНаВмененныйДоход/
        // Templates/ФормаОтчета2012Кв1_Раздел2` and both
        // `Reports/РегламентированныйОтчетПрибыль/Templates/
        // ФормаОтчета20{15Кв1,16Кв4}_Лист02_6б` store
        // `{16,<index>,{1,2,{"ru",…},{"en",…}}}` -- and the platform publishes
        // the very same fifteen elements, in the same order, for both
        // spellings. Demanding the slot cost those three documents their
        // whole `Text` drawing.
        if fields.len() == cursor.checked_add(1)? {
            if fields.get(cursor)?.trim() != "0" {
                return None;
            }
            cursor += 1;
        }
    }
    (cursor == fields.len()).then_some((format_index, members))
}

/// One drawing record.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 spreadsheet documents): the
/// record has twelve fields for the tail-less kinds - 1 `Line` (12 records),
/// 2 `Rectangle` (3) and 3 `Text` (89) - and fourteen for 5 `Picture` (576) and
/// 10 the chart family (15).  Reading those five kinds with this grammar pairs
/// every one of the 695 published drawings with exactly one record and leaves no
/// record unpaired, and re-rendering the 680 non-chart records reproduces the
/// platform's block byte for byte.  The previous grammar accepted only arity 14
/// with a bare `{0,index}` head, which is why 129 drawings were dropped.
///
/// The geometry is stored column-first (`beginColumn`, `beginRow`,
/// `beginColumnOffset`, `beginRowOffset`, then the same four for the end) and is
/// not ordered or non-negative: 9 records end left of where they begin, 2 end
/// above, and one publishes `beginColumnOffset` `-1`.  The range guard this
/// replaces refused those.
/// Validates the wrapped OLE/ActiveX payload carried in member 12 of a kind-4
/// `Object` drawing (`621e95f1-064f-11d4-9400-008048da11f9`).
///
/// Evidence (native 8.3.27.2214 `ibcmd config load` + `config export`):
/// kind-4 records with type `621e95f1-064f-11d4-9400-008048da11f9` store
/// `{{<ver>,<clsid>,<props>,<aspect>,<blob>,<flags>,<w>,<h>,<preview>,<tail>}}`
/// (observed versions `2` and `3`, CLSIDs `5c4eb2bc-9ba3-4c78-8799-8322eb1b0bea`
/// and `44f02ecc-3c4a-4473-ad07-b0db9048ad9f`), and the platform always exports
/// `<drawingType>Object</drawingType>` with `autoSize` from member 13,
/// `pictureSize` `Stretch`, and no `<object>` child element.
fn validate_moxel_object_drawing_payload(text: &str) -> Option<()> {
    let outer = split_1c_braced_fields(text, 0)?;
    if outer.len() != 1 {
        return None;
    }
    let inner = split_1c_braced_fields(outer.first()?, 0)?;
    if inner.len() != 10 {
        return None;
    }
    if !matches!(inner.first()?.trim(), "2" | "3") {
        return None;
    }
    parse_uuid_field(inner.get(1)?.trim())?;
    split_1c_braced_fields(inner.get(2)?, 0)?;
    inner.get(3)?.trim().parse::<i64>().ok()?;
    split_1c_braced_fields(inner.get(4)?, 0)?;
    inner.get(5)?.trim().parse::<i64>().ok()?;
    inner.get(6)?.trim().parse::<i64>().ok()?;
    inner.get(7)?.trim().parse::<i64>().ok()?;
    split_1c_braced_fields(inner.get(8)?, 0)?;
    split_1c_braced_fields(inner.get(9)?, 0)?;
    Some(())
}

pub fn parse_moxel_drawing(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<MoxelDrawing> {
    let fields = split_1c_braced_fields(text, 0)?;
    parse_moxel_drawing_fields(&fields, object_refs, &mut Cow::default())
}

fn parse_moxel_drawing_fields(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
    chart_stage: &mut Cow<'static, str>,
) -> Option<MoxelDrawing> {
    if !matches!(fields.len(), 12..=14) {
        return None;
    }
    let (format_index, members) = parse_moxel_drawing_format_record(fields.first()?)?;
    let begin_column = fields.get(2)?.trim().parse::<i32>().ok()?;
    let begin_row = fields.get(3)?.trim().parse::<i32>().ok()?;
    let begin_column_offset = fields.get(4)?.trim().parse::<i32>().ok()?;
    let begin_row_offset = fields.get(5)?.trim().parse::<i32>().ok()?;
    let end_column = fields.get(6)?.trim().parse::<i32>().ok()?;
    let end_row = fields.get(7)?.trim().parse::<i32>().ok()?;
    let end_column_offset = fields.get(8)?.trim().parse::<i32>().ok()?;
    let end_row_offset = fields.get(9)?.trim().parse::<i32>().ok()?;
    let id = fields.get(10)?.trim().parse::<usize>().ok()?;
    let kind_code = fields.get(1)?.trim();
    let (kind, auto_size) = if fields.len() == 12 {
        let shape = moxel_shape_name(kind_code)?;
        // The tail-less record keeps its own `autoSize` in the slot the picture
        // record spends on `pictureIndex`; all 104 observed records store 0.
        (
            MoxelDrawingKind::Shape(shape),
            fields.get(11)?.trim() != "0",
        )
    } else if fields.len() == 13 {
        // Native 8.3.27.2214 writes a 13-field kind-4 record with the nil UUID
        // (omitting the payload slot) when round-tripping `<drawingType>Object</drawingType>`.
        if kind_code != "4" || fields.get(11)?.trim() != MOXEL_NIL_UUID {
            return None;
        }
        (
            MoxelDrawingKind::Object,
            parse_moxel_chart_bool(fields.get(12)?)?,
        )
    } else {
        match kind_code {
            "4" if fields
                .get(11)?
                .trim()
                .eq_ignore_ascii_case(MOXEL_OBJECT_DRAWING_TYPE_UUID) =>
            {
                validate_moxel_object_drawing_payload(fields.get(12)?)?;
                (
                    MoxelDrawingKind::Object,
                    parse_moxel_chart_bool(fields.get(13)?)?,
                )
            }
            "5" => {
                let picture_index = fields.get(11)?.trim().parse::<usize>().ok()?;
                // Code 3 is `Tile`. Evidence (native ERP УХ 3.2.12.6): over the
                // 25 templates that publish a tiled picture, pairing each
                // `<drawing>` with the stored record that carries its `<id>`
                // gives 42 records with code 3 and every one of them is
                // published `Tile`, beside 64 code-1 `Stretch` and 9 code-0
                // `RealSize` in the same files, with no counterexample.
                // Refusing the code cost the whole drawing and renumbered the
                // `<zOrder>` of every drawing behind it.
                let picture_size = match fields.get(12)?.trim().parse::<usize>().ok()? {
                    0 => "RealSize",
                    1 => "Stretch",
                    2 => "Proportionally",
                    3 => "Tile",
                    4 => "AutoSize",
                    7 => "ByFontSize",
                    _ => return None,
                };
                (
                    MoxelDrawingKind::Picture {
                        picture_size,
                        picture_index,
                    },
                    fields.get(13)?.trim() != "0",
                )
            }
            // The chart family shares kind 10 and separates on the type uuid.
            "10" if fields
                .get(11)?
                .trim()
                .eq_ignore_ascii_case(MOXEL_CHART_TYPE_UUID)
                && fields.get(13)?.trim() == "0" =>
            {
                (
                    MoxelDrawingKind::Chart(parse_moxel_chart_with_stage(
                        fields.get(12)?,
                        object_refs,
                        chart_stage,
                    )?),
                    false,
                )
            }
            // `GanttChart` (uuid e5fdc112-...): both of native UT 11.5.27.75's
            // two records (each the only drawing in its document) decode --
            // see `parse_moxel_gantt_chart`. Unlike the plain `Chart` slot
            // above, `fields[12]` here carries one extra wrapping brace
            // around the `{19,...}` object (`{ {19,...} }`, a single member
            // with no top-level comma) -- confirmed against native UT
            // 11.5.27.75's own `1cv8.cf` (the fixture's raw payload files
            // are the ALREADY-unwrapped `{19,...}` text, sliced by a prior
            // wave searching for that marker directly, not the raw
            // `cf extract` output).
            "10" if fields
                .get(11)?
                .trim()
                .eq_ignore_ascii_case(MOXEL_GANTT_CHART_TYPE_UUID)
                && fields.get(13)?.trim() == "0" =>
            {
                let wrapped = split_1c_braced_fields(fields.get(12)?, 0)?;
                if wrapped.len() != 1 {
                    return None;
                }
                (
                    MoxelDrawingKind::GanttChart(parse_moxel_gantt_chart(
                        wrapped.first()?,
                        object_refs,
                    )?),
                    false,
                )
            }
            _ => return None,
        }
    };
    Some(MoxelDrawing {
        id,
        format_index,
        begin_row,
        begin_row_offset,
        end_row,
        end_row_offset,
        begin_column,
        begin_column_offset,
        end_column,
        end_column_offset,
        auto_size,
        // Assigned by `parse_moxel_drawings` from the sequence position.
        z_order: 0,
        members,
        kind,
    })
}

const MAX_MOXEL_CHART_BYTES: usize = 1024 * 1024;
const MAX_MOXEL_CHART_POINTS: usize = 1024;
const MAX_MOXEL_CHART_LOCALIZED_VALUES: usize = 64;
const MAX_MOXEL_CHART_DECIMAL_BYTES: usize = 4096;
const MAX_MOXEL_CHART_DECIMAL_EXPONENT: u64 = 4096;

/// Fixed tail slots shared by spreadsheet drawings and form chart attributes.
/// Variable-length series, points and scale lists precede the placement slots.
pub mod chart_layout {
    pub const DEFAULT_PLACEMENT: &str = "0";
    pub const BORDER: usize = 96;
    pub const BORDER_COLOR: usize = 95;
    pub const TITLE_BORDER_COLOR: usize = 15;
    pub const LEGEND_BORDER_COLOR: usize = 17;
    pub const CHART_BORDER_COLOR: usize = 19;
    pub const TRANSPARENT_TITLE: usize = 22;
    pub const TRANSPARENT_LEGEND: usize = 24;
    pub const PLOT_PLACEMENT: usize = 160;
    pub const LEGEND_PLACEMENT: usize = 161;
    pub const TITLE_PLACEMENT: usize = 162;
    pub const RECTANGLES_START: usize = 163;
}

/// The stored chart-kind code.
///
/// Evidence (native 1С:УТ 11.5.27.75): the 13 stored `Chart` drawings spell
/// three codes and the platform publishes exactly three kinds beside them -
/// `0` for the 6 `Line` charts of `ПроверкаКонтрагента/ФинансовыйАнализ`, `38`
/// for the 6 `Gauge` charts of `ДосьеКонтрагента/ФинансовыйАнализ` and `9` for
/// the one `StackedBar` of
/// `СравнительныйАнализПоказателейРаботыМенеджеров/СравнительныйАнализМенеджеров`.
/// A code the corpus does not spell is not this reader's case and refuses the
/// chart rather than being named on a guess - which is what writing `Line`
/// unconditionally amounted to.
fn moxel_chart_type(code: &str) -> Option<&'static str> {
    match code.trim() {
        "0" => Some("Line"),
        // `DataProcessors/АналитическийБланкСводнаяТаблица/Templates/
        // МакетФакторныйАнализВодопад` of ERP УХ 3.2.12.6 is the stand's only
        // record storing `5`, and it publishes
        // `<d3p1:chartType>StackedColumn</d3p1:chartType>`.
        "4" => Some("Column"),
        "5" => Some("StackedColumn"),
        "9" => Some("StackedBar"),
        "38" => Some("Gauge"),
        // Evidence: both of native UT 11.5.27.75's `GanttChart` templates
        // (`АнализЖурналаРегистрации/ПродолжительностьРаботыРегламентныхЗаданий`
        // and `ДлительностьОтложенногоОбновления/ДиаграммаГанта`) embed this
        // same `{74,...}` chart payload as their `field[1]`/`<d3p1:chart>`,
        // and both spell `chartType` code `6`, matching
        // `<d3p1:chartType>Column3D</d3p1:chartType>` in both native exports.
        "6" => Some("Column3D"),
        // The form chart's table names `2` `Area` (Монитор
        // `Catalogs/Запросы/Forms/ФормаАнализа`).
        "2" => Some("Area"),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MoxelChartVersion {
    V53,
    V54,
    V67,
    V73,
    V74,
    V75,
}

impl MoxelChartVersion {
    fn post_base_len(self) -> Option<usize> {
        match self {
            Self::V53 | Self::V54 => None,
            Self::V67 => Some(81),
            Self::V73 => Some(91),
            Self::V74 => Some(97),
            Self::V75 => Some(105),
        }
    }
}

struct MoxelChartPostDecoded {
    color_palette: MoxelChartPalette,
    reference_bands_palette: MoxelChartPalette,
    points_scale: MoxelChartScale,
    values_scale: MoxelChartScale,
    x_labels_orientation: Option<&'static str>,
    has_extended_scales: bool,
    is_title_init: bool,
    animation_auto: bool,
    rebuild_time: usize,
    spline_strain: usize,
    translucence_percent: String,
    funnel_neck_height_percent: String,
    funnel_neck_width_percent: String,
    funnel_gap_sum_percent: String,
    values_axis: MoxelChartAxis,
    points_axis: MoxelChartAxis,
    elements_chart: MoxelChartRectangle,
    elements_legend: MoxelChartRectangle,
    elements_title: MoxelChartRectangle,
    legend_placement: Option<&'static str>,
    plot_placement: Option<&'static str>,
    title_placement: Option<&'static str>,
}

fn parse_moxel_chart_version(data: &[&str]) -> Option<MoxelChartVersion> {
    match data.first()?.trim() {
        "53" => Some(MoxelChartVersion::V53),
        "54" => Some(MoxelChartVersion::V54),
        "67" => Some(MoxelChartVersion::V67),
        "73" => Some(MoxelChartVersion::V73),
        "74" => Some(MoxelChartVersion::V74),
        "75" => {
            let appended = data.get(data.len().checked_sub(8)?..)?;
            // Both 8.5.1.1529 CovModernSheetChart fixtures also omit the
            // eight trailing colours with this light-background palette.
            let light = [
                "{3,0,{16777215}}",
                "{3,4,{0}}",
                "{3,0,{16777215}}",
                "{3,0,{16777215}}",
                "{3,0,{3355443}}",
                "{3,0,{3355443}}",
                "{3,0,{3355443}}",
                "{3,0,{3355443}}",
            ];
            let colors = appended
                .iter()
                .map(|value| compact_moxel_chart_token(value));
            if !colors.clone().all(|value| value == "{3,4,{0}}") && !colors.eq(light) {
                return None;
            }
            Some(MoxelChartVersion::V75)
        }
        _ => None,
    }
}

/// Decodes the `post` tail for legacy Chart versions `53` and `54`.
///
/// Evidence (native 8.3.27.2214 `ibcmd config load` + `config export`):
/// * Version `53` ends after `post[19]` (20 slots, or 21 with a trailing `"0"`):
///   `animation` is always `Auto` and `rebuildTime` is always `0`.
/// * Version `54` adds `post[20]` (`animation`), `post[21]` (`rebuildTime`),
///   and `post[22]` (`00000000-...`), ending after 23 slots (or 24 with a
///   trailing `"0"`).
/// * Both versions read `elementsChart`/`elementsLegend`/`elementsTitle` from
///   `tail[82..94]`, synthesize `legendPlacement`/`plotAreaPlacement`/
///   `titleAreaPlacement` from `isShowLegend`/`isShowTitle`, read
///   `colorPalette` from `post[0]` (where code `1` maps to `Auto`) and
///   `xLabelsOrientation` / `pointsScale.labelOrientation` from `post[1]`, and
///   keep series/point colours and markers directly from their own records.
fn parse_moxel_chart_legacy_post(
    version: MoxelChartVersion,
    tail: &[&str],
    post: &[&str],
    is_show_title: bool,
    is_show_legend: bool,
) -> Option<MoxelChartPostDecoded> {
    let required_len = match version {
        MoxelChartVersion::V53 => 20usize,
        MoxelChartVersion::V54 => 23usize,
        _ => return None,
    };
    let valid_len = post.len() == required_len
        || (post.len() == required_len + 1 && post.get(required_len)?.trim() == "0");
    if !valid_len {
        return None;
    }
    let is_title_init = parse_moxel_chart_bool(post.get(7)?)?;
    validate_moxel_chart_legacy_post_prefix(
        post,
        is_title_init,
        version == MoxelChartVersion::V54,
    )?;
    let palette_name = moxel_chart_legacy_palette_name(post.first()?)?;
    let color_palette = MoxelChartPalette {
        name: palette_name,
        gradient_start_color: None,
    };
    let x_labels_orientation = moxel_chart_labels_orientation(post.get(1)?)?;
    let points_scale = MoxelChartScale {
        label_orientation: x_labels_orientation,
        ..MoxelChartScale::default()
    };
    let (animation_auto, rebuild_time) = match version {
        MoxelChartVersion::V53 => (true, 0),
        MoxelChartVersion::V54 => (
            match post.get(20)?.trim() {
                "0" => true,
                "2" => false,
                _ => return None,
            },
            parse_moxel_chart_usize(post.get(21)?)?,
        ),
        _ => return None,
    };
    let spline_strain = parse_moxel_chart_usize(post.get(12)?)?;
    let translucence_percent = normalize_moxel_chart_decimal(post.get(11)?)?;
    let funnel_neck_height_percent = moxel_chart_fraction_to_percent(post.get(13)?)?;
    let funnel_neck_width_percent = moxel_chart_fraction_to_percent(post.get(14)?)?;
    let funnel_gap_sum_percent = moxel_chart_fraction_to_percent(post.get(15)?)?;
    let elements_chart = parse_moxel_chart_rectangle(tail.get(82..86)?)?;
    let elements_legend = parse_moxel_chart_rectangle(tail.get(86..90)?)?;
    let elements_title = parse_moxel_chart_rectangle(tail.get(90..94)?)?;
    Some(MoxelChartPostDecoded {
        has_extended_scales: color_palette.name.is_some(),
        color_palette,
        reference_bands_palette: MoxelChartPalette::default(),
        points_scale,
        values_scale: MoxelChartScale::default(),
        x_labels_orientation,
        is_title_init,
        animation_auto,
        rebuild_time,
        spline_strain,
        translucence_percent,
        funnel_neck_height_percent,
        funnel_neck_width_percent,
        funnel_gap_sum_percent,
        values_axis: MoxelChartAxis::default(),
        points_axis: MoxelChartAxis::default(),
        elements_chart,
        elements_legend,
        elements_title,
        legend_placement: Some(if is_show_legend {
            "UseCoordinates"
        } else {
            "None"
        }),
        plot_placement: Some("UseCoordinates"),
        title_placement: Some(if is_show_title {
            "UseCoordinates"
        } else {
            "None"
        }),
    })
}

/// Decodes the `post` tail for Chart versions `67`, `73`, `74`, and `75`.
///
/// Version `67` ends immediately after `referenceBandsColorPaletteDescription`
/// (`post_base_len = 81`, vs `91` for `73`, `97` for `74`, and `105` for `75`).
/// `post[23]` declares `id_count` (`0`, `series_count`, or `1 + series_count`):
/// when `id_count == 0` (verified against native 8.3.27.2214 for `Chart67`
/// `len=198`), only the `{0,k,0}` id entries are omitted while the `1 +
/// series_count` `{0,0}` entries and legend list remain intact.
#[allow(clippy::too_many_arguments)]
fn parse_moxel_chart_v67_plus_post(
    post_base_len: usize,
    post: &[&str],
    series_count: usize,
    point_count: usize,
    real_series: &mut [MoxelChartSeries],
    real_extra_series: &mut MoxelChartSeries,
    real_points: &mut [MoxelChartPoint],
    object_refs: &BTreeMap<String, String>,
    stage: &mut Cow<'static, str>,
) -> Option<MoxelChartPostDecoded> {
    let n_scale = series_count.checked_add(1)?;
    let id_count = parse_moxel_chart_usize(post.get(23)?)?;
    if id_count != 0 && id_count != series_count && id_count != n_scale {
        return None;
    }
    let series_point_product = series_count.checked_mul(point_count)?;
    let expected_post_len = post_base_len
        .checked_sub(1)?
        .checked_add(id_count)?
        .checked_add(2usize.checked_mul(series_count)?)?
        .checked_add(point_count)?
        .checked_add(series_point_product)?;
    if post.len() != expected_post_len {
        *stage = format!(
            "post length (expected {expected_post_len}, got {})",
            post.len()
        )
        .into();
        return None;
    }
    let axes_position = 26usize.checked_add(id_count)?.checked_add(series_count)?;
    let rectangle_start = (chart_layout::RECTANGLES_START - 101)
        .checked_add(id_count)?
        .checked_add(2usize.checked_mul(series_count)?)?
        .checked_add(point_count)?;
    let color_palette =
        parse_moxel_chart_palette(post.get(rectangle_start.checked_add(16)?)?, object_refs)?;
    let reference_bands_palette =
        parse_moxel_chart_palette(post.get(rectangle_start.checked_add(17)?)?, object_refs)?;
    if moxel_chart_palette_name(post.first()?)? != color_palette.name {
        return None;
    }
    let points_scale =
        parse_moxel_chart_scale(post.get(axes_position.checked_add(12)?)?, object_refs)?;
    let values_scale =
        parse_moxel_chart_scale(post.get(axes_position.checked_add(13)?)?, object_refs)?;
    parse_moxel_chart_scale(post.get(axes_position.checked_add(14)?)?, object_refs)?;
    let x_labels_orientation = moxel_chart_labels_orientation(post.get(1)?)?;
    if x_labels_orientation != points_scale.label_orientation {
        return None;
    }
    let mirrored_start = post.get(axes_position.checked_add(17)?)?;
    let mirrored_start = if compact_moxel_chart_token(mirrored_start) == "{3,4,{0}}" {
        None
    } else {
        Some(parse_moxel_chart_color_with_refs(
            mirrored_start,
            object_refs,
        )?)
    };
    if mirrored_start != color_palette.gradient_start_color {
        return None;
    }
    let has_extended_scales = color_palette.name.is_some();
    let is_title_init = parse_moxel_chart_bool(post.get(7)?)?;
    let animation_auto = match post.get(20)?.trim() {
        "0" => true,
        "2" => false,
        _ => return None,
    };
    let legend_start = axes_position.checked_add(20)?;
    for (index, series) in real_series
        .iter_mut()
        .chain(std::iter::once(real_extra_series))
        .enumerate()
    {
        let entry = post.get(legend_start.checked_add(point_count)?.checked_add(index)?)?;
        let fields = split_1c_braced_fields(entry, 0)?;
        if fields.len() != 10 {
            return None;
        }
        series.color = parse_moxel_chart_color(fields.first()?)?;
        series.marker = moxel_chart_marker(fields.get(1)?)?;
    }
    for (index, point) in real_points.iter_mut().enumerate() {
        let entry = post.get(legend_start.checked_add(index)?)?;
        let fields = split_1c_braced_fields(entry, 0)?;
        if fields.len() != 1 {
            return None;
        }
        point.color = parse_moxel_chart_color(fields.first()?)?;
    }
    validate_moxel_chart_v74_post(
        post,
        series_count,
        id_count,
        is_title_init,
        axes_position,
        rectangle_start,
    )?;
    let rebuild_time = parse_moxel_chart_usize(post.get(21)?)?;
    let spline_strain = parse_moxel_chart_usize(post.get(12)?)?;
    let translucence_percent = normalize_moxel_chart_decimal(post.get(11)?)?;
    let funnel_neck_height_percent = moxel_chart_fraction_to_percent(post.get(13)?)?;
    let funnel_neck_width_percent = moxel_chart_fraction_to_percent(post.get(14)?)?;
    let funnel_gap_sum_percent = moxel_chart_fraction_to_percent(post.get(15)?)?;
    let values_axis = parse_moxel_chart_axis(post.get(axes_position)?)?;
    let points_axis = parse_moxel_chart_axis(post.get(axes_position.checked_add(1)?)?)?;
    let elements_chart =
        parse_moxel_chart_rectangle(post.get(rectangle_start..rectangle_start + 4)?)?;
    let elements_legend =
        parse_moxel_chart_rectangle(post.get(rectangle_start + 4..rectangle_start + 8)?)?;
    let elements_title =
        parse_moxel_chart_rectangle(post.get(rectangle_start + 8..rectangle_start + 12)?)?;
    let legend_placement = match post
        .get(rectangle_start - (chart_layout::RECTANGLES_START - chart_layout::LEGEND_PLACEMENT))?
        .trim()
    {
        chart_layout::DEFAULT_PLACEMENT => None,
        "5" => Some("UseCoordinates"),
        "6" => Some("None"),
        _ => return None,
    };
    let plot_placement = match post
        .get(rectangle_start - (chart_layout::RECTANGLES_START - chart_layout::PLOT_PLACEMENT))?
        .trim()
    {
        chart_layout::DEFAULT_PLACEMENT => None,
        "1" => Some("UseCoordinates"),
        _ => return None,
    };
    let title_placement = match post
        .get(rectangle_start - (chart_layout::RECTANGLES_START - chart_layout::TITLE_PLACEMENT))?
        .trim()
    {
        chart_layout::DEFAULT_PLACEMENT => None,
        "1" => Some("UseCoordinates"),
        "8" => Some("None"),
        _ => return None,
    };
    Some(MoxelChartPostDecoded {
        color_palette,
        reference_bands_palette,
        points_scale,
        values_scale,
        x_labels_orientation,
        has_extended_scales,
        is_title_init,
        animation_auto,
        rebuild_time,
        spline_strain,
        translucence_percent,
        funnel_neck_height_percent,
        funnel_neck_width_percent,
        funnel_gap_sum_percent,
        values_axis,
        points_axis,
        elements_chart,
        elements_legend,
        elements_title,
        legend_placement,
        plot_placement,
        title_placement,
    })
}

fn parse_moxel_chart(text: &str, object_refs: &BTreeMap<String, String>) -> Option<MoxelChart> {
    parse_moxel_chart_with_stage(text, object_refs, &mut Cow::default())
}

// Keep the stage reached by the normal decoder on early return. Only a length
// mismatch needs a formatted message; the chart's field values stay private.
fn parse_moxel_chart_with_stage(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    stage: &mut Cow<'static, str>,
) -> Option<MoxelChart> {
    *stage = "header".into();
    if text.len() > MAX_MOXEL_CHART_BYTES {
        return None;
    }
    let data = moxel_chart_payload_fields(text)?;
    let version = parse_moxel_chart_version(&data)?;
    if data.len() > MAX_MOXEL_CHART_POINTS * 16 {
        return None;
    }
    let series_cur_id = parse_moxel_chart_usize(data.get(1)?)?;
    let points_cur_id = parse_moxel_chart_usize(data.get(2)?)?;
    let is_series_design = parse_moxel_chart_bool(data.get(3)?)?;
    // `series_count == 0` is a real, native-published state, not an absence:
    // native UT 11.5.27.75's
    // `Reports/СравнительныйАнализПоказателейРаботыМенеджеров/Templates/СравнительныйАнализМенеджеров`
    // publishes `<d3p1:realSeriesCount>0</d3p1:realSeriesCount>` with
    // `<d3p1:realPointCount>0</d3p1:realPointCount>` alongside it (a template
    // chart whose series/points are populated at runtime) while still
    // carrying the one mandatory `realExSeriesData` this reader always parses
    // below, and a negative `<d3p1:curSeries>-1</d3p1:curSeries>` (see
    // `cur_series` below).
    //
    // `post`'s middle third (`validate_moxel_chart_v74_post`) is not a fixed
    // offset table: past the fixed uuid literal at `post[22]` it opens a
    // length-prefixed pair of scale-item id lists (`post[23]` is their shared
    // count `N`), the values/points axes sit right after that pair, and the
    // per-scale-item legend list much further down (`entries`, just before
    // the `elements*` rectangles) carries one more record per real series.
    // Evidence: `$D/kit/seed.sh` on a hand-built `CommonTemplate` carrying
    // exactly this empty chart reproduces it byte for byte (round-trips
    // through the platform unchanged), and three single-member variations of
    // that same seed -- one real series added, one real point added, and
    // both together -- each grow the raw tuple by exactly the tokens this
    // reader now accounts for: adding one series inserts one `{0,K,0}`/`{0,0}`
    // pair right after `post[24]` (so `N` reads `2`) and one legend record
    // near the rectangles; adding one point (series still empty) inserts one
    // smaller single-colour legend record in the same spot. `N = 1 +
    // series_count` and the legend list carries `point_count + series_count
    // + 1` records (points first, then real series, then the mandatory extra
    // series) is what both seed pairs and the pre-existing 13-record corpus
    // (all `series_count == 1`) agree on.
    *stage = "series".into();
    let series_count = parse_moxel_chart_usize(data.get(4)?)?;
    // The record's own length is the bound: each series owns eleven members
    // of it, so a count past `data.len()` names members the record does not
    // have. The flat 64 this used to carry was below a real document -
    // ERP УХ's `DataProcessors/ДокументооборотСКонтролирующимиОрганами/
    // Templates/ДиагностикаОтчетности_Подсказки` stores 75.
    if series_count.checked_mul(11)? > data.len() {
        return None;
    }

    let mut cursor = 5usize;
    let mut real_series = Vec::with_capacity(series_count);
    for _ in 0..series_count {
        real_series.push(parse_moxel_chart_series(
            data.get(cursor..cursor.checked_add(11)?)?,
        )?);
        cursor += 11;
    }
    let mut real_extra_series =
        parse_moxel_chart_series(data.get(cursor..cursor.checked_add(11)?)?)?;
    cursor += 11;
    *stage = "points".into();
    let is_points_design = parse_moxel_chart_bool(data.get(cursor)?)?;
    // Same evidence as `series_count`: the same template chart also
    // publishes `realPointCount=0` rather than omitting the count.
    let point_count = parse_moxel_chart_usize(data.get(cursor + 1)?)?;
    if point_count > MAX_MOXEL_CHART_POINTS {
        return None;
    }
    cursor += 2;
    let mut real_points = Vec::with_capacity(point_count);
    for _ in 0..point_count {
        real_points.push(parse_moxel_chart_point(
            data.get(cursor..cursor.checked_add(11)?)?,
        )?);
        cursor += 11;
    }
    *stage = "front and data length".into();
    let tail = data.get(cursor..)?;
    let real_data_count = series_count.checked_mul(point_count)?;
    let real_data_slots = real_data_count.checked_mul(3)?;
    let post_start = 100usize.checked_add(real_data_slots)?;
    if post_start > tail.len() {
        return None;
    }

    *stage = "front".into();
    // A negative `curSeries` is native, not a parse failure: the empty-chart
    // template above publishes `<d3p1:curSeries>-1</d3p1:curSeries>` (no
    // series exists to be "current"), spelled `-1` in the raw tuple too.
    let cur_series = tail.first()?.trim().parse::<isize>().ok()?;
    let cur_point = parse_moxel_chart_usize(tail.get(1)?)?;
    let chart_type = moxel_chart_type(tail.get(2)?)?;
    let labels_location = match tail.get(5)?.trim() {
        "0" => "Edge",
        "4" => "Auto",
        _ => return None,
    };
    let title = parse_moxel_chart_localized(tail.get(11)?)?;
    // Evidence: native UT 11.5.27.75's two `GanttChart` templates both
    // publish `<d3p1:isShowTitle>true</d3p1:isShowTitle>` where all 13
    // pre-existing corpus records store `"0"`/`false` at `tail[12]`.
    let is_show_title = parse_moxel_chart_bool(tail.get(12)?)?;
    // `isShowLegend` is a real, evidenced two-state field, not a constant:
    // the pre-existing 13 corpus records all store `"0"` (`false`) with
    // `legendPlacement == None`; the target record and a seed variation that
    // clears its `<d3p1:legendPlacement>` back to `None` agree that
    // `tail[13]` flips with it (`"1"`/`true` under `UseCoordinates`). See
    // `validate_moxel_chart_v74_front`'s use of the same flag below.
    let is_show_legend = parse_moxel_chart_bool(tail.get(13)?)?;
    // `ttlBorder`/`lgBorder`/`chBorder` each carry their own width/style
    // record right before their (still-literal) `...Color` slot -- see
    // `parse_moxel_chart_border`. Evidence: the two `GanttChart` templates
    // spell three independent combinations
    // (`0`/`WithoutBorder`,`0`/`WithoutBorder`,`1`/`Single` and
    // `0`/`WithoutBorder`,`1`/`WithoutBorder`,`1`/`Single`) against the
    // pre-existing corpus's uniform `0`/`WithoutBorder` for all three.
    let ttl_border = parse_moxel_chart_border(tail.get(14)?)?;
    let lg_border = parse_moxel_chart_border(tail.get(16)?)?;
    let ch_border = parse_moxel_chart_border(tail.get(18)?)?;
    // Evidence: `АнализЖурналаРегистрации/...` publishes
    // `<d3p1:transparent>true</d3p1:transparent>` at `tail[20]` where all 13
    // corpus records (and `ДлительностьОтложенногоОбновления/...`) store
    // `"0"`/`false`.
    let transparent = parse_moxel_chart_bool(tail.get(20)?)?;
    // `ttlFont`/`legFont`/`chFont` share the general font descriptor shape
    // (`parse_masked_font`, extended with an `AutoFont` arm for this corpus):
    // both `GanttChart` templates diverge from the pre-existing corpus's
    // uniform `ref="style:TextFont" kind="StyleItem"` -- one spells
    // `AutoFont`/`AutoFont`/`ref="style:SmallTextFont"`, the other an
    // identical explicit `faceName="Arial" height="8" ... kind="Absolute"`
    // for all three.
    let ttl_font = parse_masked_font(tail.get(31)?, &BTreeMap::new())?;
    let leg_font = parse_masked_font(tail.get(32)?, &BTreeMap::new())?;
    let ch_font = parse_masked_font(tail.get(33)?, &BTreeMap::new())?;
    // Evidence: `ДлительностьОтложенногоОбновления/...` is the only one of
    // the two `GanttChart` templates (plus the 13-record corpus) whose
    // `tail[65]`/`tail[81]` diverge from the shared default, matching its
    // `<d3p1:legendScrollEnable>true</d3p1:legendScrollEnable>` (all other
    // 14 records `false`) and `<d3p1:animation>DontUse</d3p1:animation>`
    // (all other 14 records `Auto`) -- the only two content differences
    // left unexplained in this region once title/border/font/transparent
    // above are accounted for.
    let legend_scroll_enable = parse_moxel_chart_bool(tail.get(65)?)?;
    // `isRandomizedNewValues` is a real two-state field, not the literal `1`
    // this reader asserted: of the 58 chart records the stand carries, 57
    // store `"1"` and publish `true`, and `DataProcessors/
    // ДокументооборотСКонтролирующимиОрганами/Templates/
    // ДиагностикаОтчетности_Подсказки` stores `"0"` and publishes `false`.
    let is_randomized_new_values = parse_moxel_chart_bool(tail.get(99)?)?;
    // `elementsIsInit` is `tail[81]`, read as the plain boolean it is.
    //
    // Both slots this reader used before are disproven by a single record.
    // `tail[84]` (read as "not `"0"`") is a geometry cache, and 1С:УТ
    // 11.5.27.75's own charts disprove it: all twelve `Chart` records of
    // `DataProcessors/ПроверкаКонтрагента/Templates/ФинансовыйАнализ` and
    // `Reports/ДосьеКонтрагента/Templates/ФинансовыйАнализ` store `"0"`
    // there and every one publishes `<d3p1:elementsIsInit>true</...>`.
    // `post[20]` (read as `"0"` -> `true`, `"2"` -> `false`) separated the
    // twenty records observed at that time, but ERP УХ 3.2.12.6's
    // `DataProcessors/ДокументооборотСКонтролирующимиОрганами/Templates/
    // ДиагностикаОтчетности_Подсказки` stores `"0"` there and publishes
    // `false`.
    //
    // Over the complete corpus of MXL chart records the stand carries -- all
    // 58 of them, from the 23 templates of ERP УХ 3.2.12.6, 1С:УТ
    // 11.5.27.75, БСП demo/base 3.1.12.297 and Документооборот КОРП
    // 3.0.21.3 whose native `Template.xml` publishes `elementsIsInit` at all
    // -- `tail[81]` reads `"1"` in each of the 52 records that publish
    // `true` and `"0"` in each of the six that publish `false`, with no
    // exception. `post[20]` is what carries `animation` instead (see
    // `animation_auto` below): the six `false` records are the five
    // `ДлительностьОтложенногоОбновления/ДиаграммаГанта` copies plus
    // `ДиагностикаОтчетности_Подсказки`, and only the first five publish
    // `DontUse`.
    //
    // The old `tail[89]` cross-check (`"0"` exactly when `isShowLegend &&
    // elementsIsInit`) is gone with it: `ДиагностикаОтчетности_Подсказки`
    // stores `"0"` there with `isShowLegend == true` and `elementsIsInit ==
    // false`, and the slot's own values across the corpus (`0`, `1`,
    // `4.61e-1`, `4.72e-1`) are those of the design-time geometry cache
    // documented on `validate_moxel_chart_v74_front`, not of a flag.
    //
    // Historical note on the slot this replaces:
    //
    // The slot this reader used before -- `tail[84]`, read as "not `"0"`" --
    // is a geometry cache, not the flag, and 1С:УТ 11.5.27.75's own charts
    // disprove it. All twelve `Chart` records of
    // `DataProcessors/ПроверкаКонтрагента/Templates/ФинансовыйАнализ` and
    // `Reports/ДосьеКонтрагента/Templates/ФинансовыйАнализ` store `"0"` at
    // `tail[84]`, yet every one of them publishes
    // `<d3p1:elementsIsInit>true</d3p1:elementsIsInit>` in the native export,
    // beside populated `elementsLegend`/`elementsTitle` rectangles and the
    // `legendPlacement`/`titleAreaPlacement` pair that only an initialized
    // record publishes at all. Under `tail[84]` all twelve read `false`, the
    // reader then demanded the `elementsIsInit == false` cache pattern,
    // failed to find it, and refused the whole drawing -- which is why both
    // templates lost all six of their charts.
    //
    // Over the twenty chart records now observed -- those twelve, the six
    // `moxel-chart-series-count-zero` seeds, and both `GanttChart`
    // templates' embedded charts -- `post[20]` separates the one
    // `elementsIsInit == false` record
    // (`ДлительностьОтложенногоОбновления/ДиаграммаГанта`, `"2"`) from the
    // nineteen `true` ones (`"0"`) exactly, while `tail[84]` puts thirteen
    // of the nineteen on the wrong side. The whole `tail[84]`, `[86]`,
    // `[87]`, `[88]`, `[90]`, `[92]`, `[93]` cluster reads `0,0,0,1,0,1,1`
    // in the twelve УТ records just as it does in the `false` one, so it
    // tracks whether the *legend and title geometry* was ever computed, not
    // whether the elements were initialized; nothing in the published XML
    // depends on it either way (see `validate_moxel_chart_v74_front`).
    //
    // (end of the historical note)
    let elements_is_init = parse_moxel_chart_bool(tail.get(81)?)?;
    validate_moxel_chart_v74_front(tail)?;
    // The chart's own label, background and text colours were literals every
    // 8.3.27 stand record agreed on (`style:FormTextColor`,
    // `style:FormBackColor`, `#FFFFFF`); the 8.5.1.1150 BSP Gantt templates
    // store the automatic colour in all eight and the platform prints `auto`,
    // so they are read like any other chart colour.
    let front_colors = MOXEL_CHART_FRONT_COLOR_SLOTS
        .iter()
        .map(|slot| parse_moxel_chart_color(tail.get(*slot)?))
        .collect::<Option<Vec<_>>>()?;
    let values_scale_format = parse_moxel_chart_localized(tail.get(39)?)?;
    let is_auto_series_name = parse_moxel_chart_bool(tail.get(43)?)?;
    // Evidence: the same target record publishes
    // `<d3p1:isAutoPointName>true</d3p1:isAutoPointName>` where all 13
    // corpus records store `"0"`/`false` at `tail[44]`.
    let is_auto_point_name = parse_moxel_chart_bool(tail.get(44)?)?;
    let max_series = parse_moxel_chart_usize(tail.get(46)?)?;
    let base_val = parse_moxel_chart_usize(tail.get(49)?)?;
    let is_outline = parse_moxel_chart_bool(tail.get(50)?)?;
    let gauge_bands = parse_moxel_chart_gauge_bands(tail.get(69)?)?;
    // Evidence: the target record's `scaleColor` is `{3,4,{0}}` ("auto") at
    // `tail[42]`, not the `{3,0,{11119017}}` (`#A9A9A9`) literal all 13
    // corpus records share.
    let scale_color = parse_moxel_chart_color(tail.get(42)?)?;
    // Evidence: the target record's `gaugeThickness`/`gaugeBushThickness`
    // read `5`/`4` at `tail[72]`/`tail[75]` where all 13 corpus records
    // (chart type aside) store the `2`/`5` this reader used to hard-code.
    let gauge_thickness = parse_moxel_chart_usize(tail.get(72)?)?;
    let gauge_bush_thickness = parse_moxel_chart_usize(tail.get(75)?)?;
    let auto_max_value = parse_moxel_chart_bool(tail.get(77)?)?;
    let user_max_value = normalize_moxel_chart_decimal(tail.get(78)?)?;
    let auto_min_value = parse_moxel_chart_bool(tail.get(79)?)?;
    let user_min_value = normalize_moxel_chart_decimal(tail.get(80)?)?;

    *stage = "data".into();
    let mut real_data_items = Vec::with_capacity(real_data_count);
    for item_index in 0..real_data_count {
        let item_start = 100 + item_index * 3;
        real_data_items.push(parse_moxel_chart_data_item(
            tail.get(item_start)?,
            tail.get(item_start + 1)?,
            tail.get(item_start + 2)?,
        )?);
    }

    *stage = "post".into();
    let post = tail.get(post_start..)?;
    let decoded_post = match version.post_base_len() {
        Some(post_base_len) => parse_moxel_chart_v67_plus_post(
            post_base_len,
            post,
            series_count,
            point_count,
            &mut real_series,
            &mut real_extra_series,
            &mut real_points,
            object_refs,
            stage,
        )?,
        None => parse_moxel_chart_legacy_post(version, tail, post, is_show_title, is_show_legend)?,
    };

    *stage = "front".into();
    Some(MoxelChart {
        border: parse_moxel_chart_border(tail.get(chart_layout::BORDER)?)?,
        border_color: parse_moxel_chart_color(tail.get(chart_layout::BORDER_COLOR)?)?,
        ttl_border_color: parse_moxel_chart_color(tail.get(chart_layout::TITLE_BORDER_COLOR)?)?,
        lg_border_color: parse_moxel_chart_color(tail.get(chart_layout::LEGEND_BORDER_COLOR)?)?,
        ch_border_color: parse_moxel_chart_color(tail.get(chart_layout::CHART_BORDER_COLOR)?)?,
        transparent_title: parse_moxel_chart_bool(tail.get(chart_layout::TRANSPARENT_TITLE)?)?,
        transparent_legend: parse_moxel_chart_bool(tail.get(chart_layout::TRANSPARENT_LEGEND)?)?,
        legend_placement: decoded_post.legend_placement,
        plot_placement: decoded_post.plot_placement,
        title_placement: decoded_post.title_placement,
        front_colors,
        series_cur_id,
        points_cur_id,
        is_series_design,
        real_series,
        real_extra_series,
        is_points_design,
        real_points,
        cur_series,
        cur_point,
        chart_type,
        labels_location,
        title,
        is_show_title,
        is_show_legend,
        has_extended_scales: decoded_post.has_extended_scales,
        is_title_init: decoded_post.is_title_init,
        ttl_border,
        lg_border,
        ch_border,
        transparent,
        ttl_font,
        leg_font,
        ch_font,
        scale_color,
        values_scale_format,
        is_auto_series_name,
        is_auto_point_name,
        max_series,
        base_val,
        is_outline,
        animation_auto: decoded_post.animation_auto,
        rebuild_time: decoded_post.rebuild_time,
        legend_scroll_enable,
        is_randomized_new_values,
        gauge_bands,
        gauge_thickness,
        gauge_bush_thickness,
        auto_max_value,
        user_max_value,
        auto_min_value,
        user_min_value,
        elements_is_init,
        real_data_items,
        spline_strain: decoded_post.spline_strain,
        translucence_percent: decoded_post.translucence_percent,
        funnel_neck_height_percent: decoded_post.funnel_neck_height_percent,
        funnel_neck_width_percent: decoded_post.funnel_neck_width_percent,
        funnel_gap_sum_percent: decoded_post.funnel_gap_sum_percent,
        elements_chart: decoded_post.elements_chart,
        elements_legend: decoded_post.elements_legend,
        elements_title: decoded_post.elements_title,
        values_axis: decoded_post.values_axis,
        points_axis: decoded_post.points_axis,
        x_labels_orientation: decoded_post.x_labels_orientation,
        is_show_scale: parse_moxel_chart_bool(tail.get(34)?)?,
        is_show_scale_vl: parse_moxel_chart_bool(tail.get(35)?)?,
        is_show_series_scale: parse_moxel_chart_bool(tail.get(36)?)?,
        is_show_points_scale: parse_moxel_chart_bool(tail.get(37)?)?,
        is_show_values_scale: parse_moxel_chart_bool(tail.get(38)?)?,
        color_palette: decoded_post.color_palette,
        reference_bands_palette: decoded_post.reference_bands_palette,
        points_scale: decoded_post.points_scale,
        values_scale: decoded_post.values_scale,
    })
}

const MAX_MOXEL_GANTT_CHART_BYTES: usize = 1024 * 1024;

/// `GanttChart`'s `field[2]` (`<d3p1:points>`) / `field[3]`
/// (`<d3p1:series>`): the two records share this exact shape apart from one
/// extra `picture`/`font` pair `points` alone carries (see the two call
/// sites), each varying in exactly two places -- `baseData` (the numeric
/// cache-template id `<d3p1:value><d3p1:baseData>` publishes verbatim) and
/// `autoText`. Everything else is read as a positional literal: no
/// observation ties any of it to anything the native XML publishes
/// differently between the two `GanttChart` records.
struct MoxelGanttSeriesLikeData {
    base_data: String,
    auto_text: bool,
}

/// `{1,{3,0,1,0,{2,<key record>,<picture>,<font>},<contentCacheItem>,
/// <autoText>,0}}` -- `field[2]`'s exact shape (`<d3p1:points>`, with `font`/
/// `picture` members `<d3p1:series>` does not carry).
fn parse_gantt_points_data(text: &str) -> Option<MoxelGanttSeriesLikeData> {
    let outer = split_1c_braced_fields(text, 0)?;
    if outer.len() != 2 || compact_moxel_chart_token(outer.first()?) != "1" {
        return None;
    }
    let inner = split_1c_braced_fields(outer.get(1)?, 0)?;
    if inner.len() != 8
        || compact_moxel_chart_token(inner.first()?) != "3"
        || inner.get(1)?.trim() != "0"
        || inner.get(2)?.trim() != "1"
        || inner.get(3)?.trim() != "0"
        || inner.get(7)?.trim() != "0"
    {
        return None;
    }
    let value = split_1c_braced_fields(inner.get(4)?, 0)?;
    if value.len() != 4 || compact_moxel_chart_token(value.first()?) != "2" {
        return None;
    }
    let base_data = gantt_series_key_record_base_data(value.get(1)?)?;
    if compact_moxel_chart_token(value.get(2)?) != "{4,0,{0},\"\",-1,-1,1,0,\"\"}" {
        return None;
    }
    let font = parse_masked_font(value.get(3)?, &BTreeMap::new())?;
    // The points-value emitter represents only a plain AutoFont. Refuse
    // other fonts until their members can be retained through the model.
    if font.kind != "AutoFont" || font.height.is_some() {
        return None;
    }
    if compact_moxel_chart_token(inner.get(5)?)
        != "{0,1,{0,{0,{3,0,{0}},{3,0,{0}}},{3,4,{0}},{3,4,{0}}}}"
    {
        return None;
    }
    let auto_text = parse_moxel_chart_bool(inner.get(6)?)?;
    Some(MoxelGanttSeriesLikeData {
        base_data,
        auto_text,
    })
}

/// `{0,{3,0,1,0,{3,<key record>},<contentCacheItem>,<autoText>,0}}` --
/// `field[3]`'s exact shape (`<d3p1:series>`, no `font`/`picture` members).
fn parse_gantt_series_data(text: &str) -> Option<MoxelGanttSeriesLikeData> {
    let outer = split_1c_braced_fields(text, 0)?;
    if outer.len() != 2 || outer.first()?.trim() != "0" {
        return None;
    }
    let inner = split_1c_braced_fields(outer.get(1)?, 0)?;
    if inner.len() != 8
        || compact_moxel_chart_token(inner.first()?) != "3"
        || inner.get(1)?.trim() != "0"
        || inner.get(2)?.trim() != "1"
        || inner.get(3)?.trim() != "0"
        || inner.get(7)?.trim() != "0"
    {
        return None;
    }
    let value = split_1c_braced_fields(inner.get(4)?, 0)?;
    if value.len() != 2 || compact_moxel_chart_token(value.first()?) != "3" {
        return None;
    }
    let base_data = gantt_series_key_record_base_data(value.get(1)?)?;
    if compact_moxel_chart_token(inner.get(5)?) != "{0,1,{0,{0,{3,0,{0}},{3,0,{0}}},{3,0,{0}}}}" {
        return None;
    }
    let auto_text = parse_moxel_chart_bool(inner.get(6)?)?;
    Some(MoxelGanttSeriesLikeData {
        base_data,
        auto_text,
    })
}

/// `{8,0,0,0,0,0,{"U"},{1,0},{"U"},0,<baseData>}` -- the `itemKey`..
/// `baseData` key record both `points`' and `series`' `value` element share.
/// Only `baseData` (the last member) is read as a field; the rest is a
/// literal no observation varies (`itemKey`/`key`/`parentKey`/`leftKey`/
/// `rightKey`/`extKey` all `0`, `title` empty, two `{"U"}` markers this
/// reader does not interpret, `cacheKey` `0`).
fn gantt_series_key_record_base_data(text: &str) -> Option<String> {
    let fields = split_1c_braced_fields(text, 0)?;
    const PREFIX: [&str; 9] = ["8", "0", "0", "0", "0", "0", "{\"U\"}", "{1,0}", "{\"U\"}"];
    if fields.len() != 11 || fields.get(9)?.trim() != "0" {
        return None;
    }
    for (index, expected) in PREFIX.iter().enumerate() {
        if compact_moxel_chart_token(fields.get(index)?) != *expected {
            return None;
        }
    }
    Some(fields.get(10)?.trim().to_string())
}

/// The `Minute`/`Hour`/`Day`/`Month` codes `field[9]`'s `fixedVariantMeasure`
/// and `field[7]`'s nested `timeScale.level.measure` share -- both `GanttChart`
/// records spell all four codes between the two of them (`10`/`20` for
/// `level.measure`, `30`/`50` for `fixedVariantMeasure`), evenly spaced by
/// `10`, suggesting a longer ladder (`Second`, `Week`, `Quarter`, `Year`) this
/// reader has not observed and therefore does not guess at. Src supplies
/// native evidence for `40` (Week) and `70` (Year).
fn moxel_gantt_time_measure(code: &str) -> Option<&'static str> {
    match code.trim() {
        // The form Gantt chart's table publishes `5` as `Second`.
        "5" => Some("Second"),
        "10" => Some("Minute"),
        "20" => Some("Hour"),
        "30" => Some("Day"),
        "40" => Some("Week"),
        "50" => Some("Month"),
        "60" => Some("Quarter"),
        "70" => Some("Year"),
        _ => None,
    }
}

/// `field[7]`, `<d3p1:timeScale>`: `{3,0,N,<level>*N,<transparent>,
/// <backColor>,<textColor>,<currentLevel>}`. `placement` (`Top` on the
/// observed records) is the fixed `3,0` prefix; `transparent`
/// (`false`) and `textColor` (`style:FormTextColor`) are literals too, no
/// observation varying them either.
struct MoxelGanttTimeScale {
    levels: Vec<MoxelGanttTimeScaleLevel>,
    current_level: usize,
    back_color: String,
}

struct MoxelGanttTimeScaleLevel {
    measure: &'static str,
    show: bool,
    day_format_rule: &'static str,
    line_style: &'static str,
    format: Vec<MoxelLocalizedValue>,
}

fn parse_gantt_time_scale(text: &str) -> Option<MoxelGanttTimeScale> {
    let fields = split_1c_braced_fields(text, 0)?;
    let count = fields.get(2)?.trim().parse::<usize>().ok()?;
    if count == 0
        || count > 128
        || fields.len() != 7 + count
        || compact_moxel_chart_token(fields.first()?) != "3"
        || fields.get(1)?.trim() != "0"
        || fields.get(3 + count)?.trim() != "0"
        || compact_moxel_chart_token(fields.get(5 + count)?) != "{3,3,{-3}}"
    {
        return None;
    }
    let current_level = fields.get(6 + count)?.trim().parse::<usize>().ok()?;
    if current_level >= count {
        return None;
    }
    let mut levels = Vec::with_capacity(count);
    for field in fields.get(3..3 + count)? {
        let level = split_1c_braced_fields(field, 0)?;
        if level.len() != 12
            || compact_moxel_chart_token(level.first()?) != "8"
            || level.get(2)?.trim() != "1"
            || compact_moxel_chart_token(level.get(5)?) != "{3,0,{12632256}}"
            || compact_moxel_chart_token(level.get(8)?) != "{0,{1,0,0}}"
            || compact_moxel_chart_token(level.get(9)?) != "{3,4,{0}}"
            || compact_moxel_chart_token(level.get(10)?) != "{3,4,{0}}"
            || level.get(11)?.trim() != "1"
        {
            return None;
        }
        let measure = moxel_gantt_time_measure(level.get(1)?)?;
        let line_style = match compact_moxel_chart_token(level.get(4)?).as_str() {
            "{4,0,{0},1,1,0,e5cabe59-d992-4d31-8086-3116931aff81,0}" => "Solid",
            "{4,0,{0},2,1,0,e5cabe59-d992-4d31-8086-3116931aff81,0}" => "Dotted",
            _ => return None,
        };
        let format = parse_moxel_localized_values(level.get(7)?)?;
        let show = parse_moxel_chart_bool(level.get(3)?)?;
        let day_format_rule = match level.get(6)?.trim() {
            "2" => "WeekDay",
            "3" => "MonthDayWeekDay",
            _ => return None,
        };
        levels.push(MoxelGanttTimeScaleLevel {
            measure,
            show,
            day_format_rule,
            line_style,
            format,
        });
    }
    let back_color = parse_moxel_chart_color(fields.get(4 + count)?)?;
    Some(MoxelGanttTimeScale {
        levels,
        current_level,
        back_color,
    })
}

#[cfg(test)]
mod gantt_multilevel_tests {
    use super::*;

    #[test]
    fn native_font_tests_gantt_points_refuse_unrepresented_font_members() {
        let text = include_str!(
            "../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-gantt-multiple-levels/object-payload.txt"
        );
        let fields = split_1c_braced_fields(text, 0).unwrap();
        let points = fields[2];
        assert!(parse_gantt_points_data(points).is_some());
        let mut accepted = Vec::new();
        for font in ["{7,3,2,90,1,100}", "{7,1,3,{1},120,\"Arial\",1,100}"] {
            let changed = points.replacen("{7,3,0,1,100}", font, 1);
            assert_ne!(changed, points);
            if parse_gantt_points_data(&changed).is_some() {
                accepted.push(font);
            }
        }
        assert!(
            accepted.is_empty(),
            "unrepresented fonts accepted: {accepted:?}"
        );
    }

    #[test]
    fn native_four_level_gantt_components_decode() {
        let text = include_str!(
            "../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-gantt-multiple-levels/object-payload.txt"
        );
        let fields = split_1c_braced_fields(text, 0).unwrap();
        let chart = split_1c_braced_fields(fields[1], 0).unwrap();
        assert!(
            parse_moxel_chart(&format!("{{{},{}}}", chart[1], chart[2]), &BTreeMap::new())
                .is_some(),
            "chart"
        );
        assert!(parse_gantt_points_data(fields[2]).is_some(), "points");
        assert!(parse_gantt_series_data(fields[3]).is_some(), "series");
        let scale = parse_gantt_time_scale(fields[7]).expect("time scale");
        assert_eq!(scale.levels.len(), 4);
        assert_eq!(scale.current_level, 1);
    }

    #[test]
    fn quarter_scale_uses_the_same_time_code_as_the_writer() {
        let text = include_str!(
            "../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-gantt-multiple-levels/object-payload.txt"
        );
        let fields = split_1c_braced_fields(text, 0).unwrap();
        let scale = fields[7].replacen("{8,40,", "{8,60,", 1);
        let decoded = parse_gantt_time_scale(&scale).unwrap();
        assert_eq!(decoded.levels[0].measure, "Quarter");
        assert_eq!(decoded.levels.len(), 4);
        assert_eq!(decoded.current_level, 1);
        assert!(parse_gantt_time_scale(&scale.replacen("{8,60,", "{8,80,", 1)).is_none());
    }
}

/// `field[12]`/`[13]`/`[14]` (`fullIntervalBegin`/`fullIntervalEnd`/
/// `visualBegin`): a bare 14-digit `YYYYMMDDHHMMSS` numeric string, matching
/// the ISO `YYYY-MM-DDTHH:MM:SS` native XML publishes byte for byte once the
/// four separators are inserted back. Confirmed on both `GanttChart`
/// records' three date fields each (six total, none sharing a value).
fn parse_moxel_gantt_date(text: &str) -> Option<String> {
    let digits = text.trim();
    if digits.len() != 14 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{}-{}-{}T{}:{}:{}",
        &digits[0..4],
        &digits[4..6],
        &digits[6..8],
        &digits[8..10],
        &digits[10..12],
        &digits[12..14]
    ))
}

/// `{19, field[1..33)}`: `field[1]` is the plain `Chart` payload
/// `parse_moxel_chart` already reads (see `MoxelGanttChart`'s doc comment);
/// `field[2..33)` are decoded/validated here. Only two native examples exist
/// in the whole corpus (native UT 11.5.27.75's
/// `АнализЖурналаРегистрации/ПродолжительностьРаботыРегламентныхЗаданий` and
/// `ДлительностьОтложенногоОбновления/ДиаграммаГанта`), so every literal
/// below is validated against both, not derived from a larger sample.
fn parse_moxel_gantt_chart(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<MoxelGanttChart> {
    if text.len() > MAX_MOXEL_GANTT_CHART_BYTES {
        return None;
    }
    let mut fields = split_1c_braced_fields(text, 0)?.to_vec();
    // Version 17 stops four members short of 18 (ERP WE 2.5 `Reports/
    // АнализЖурналаРегистрации/Templates/ПродолжительностьРаботыРегламентныхЗаданий`)
    // and the platform publishes for the missing 27..=30 what an 18 publishes
    // for `{0,0,0}`, `0`, `0`, `0` -- the same reading the form attribute's
    // Gantt settings take.
    ibcmd_schema::gantt::expand_revision_17(&mut fields, "0");
    // The record's own version. 19 carries two trailing members 18 does not,
    // and nothing else about the record moves: over the eleven `GanttChart`
    // records of the stand (both templates of ERP УХ 3.2.12.6, 1С:УТ
    // 11.5.27.75, БСП demo/base 3.1.12.297 and Документооборот КОРП
    // 3.0.21.3, plus `Documents/ЗаказНаПроизводство/Templates/
    // ПФ_MXL_ДиаграммаГрафикаПроизводства`), members 0..=30 line up slot for
    // slot in both versions -- the same `keepScaleVariant`, the same
    // `noneVariantChars`/`noneVariantMeasure` literals, the same
    // `backIntervals` record, the same `linksColor`/`linksLine`.
    //
    // `Reports/ДлительностьОтложенногоОбновления/Templates/ДиаграммаГанта` of
    // ERP УХ 3.2.12.6 is the one version-18 record, and it publishes
    // `<d3p1:textPlacement>Auto</d3p1:textPlacement>` -- what the ten
    // version-19 records publish when their member 31 stores `"0"`. Demanding
    // 33 members refused its whole drawing.
    let tail = ibcmd_schema::gantt::GanttTail::read(&fields).ok()?;
    // `field[1]` is `{0,{11},{74,...}}`: strip the leading `0,` marker and
    // re-wrap the remaining two-tuple the way `parse_moxel_chart` expects.
    let chart_triple = split_1c_braced_fields(fields.get(1)?, 0)?;
    if chart_triple.len() != 3 || chart_triple.first()?.trim() != "0" {
        return None;
    }
    let chart = parse_moxel_chart(
        &format!("{{{},{}}}", chart_triple.get(1)?, chart_triple.get(2)?),
        object_refs,
    )?;

    let points = parse_gantt_points_data(fields.get(2)?)?;
    let series = parse_gantt_series_data(fields.get(3)?)?;
    // Two more design-time-only fields no observation ties to any XML
    // content, same treatment as the plain `Chart`'s own literal-heavy
    // regions -- see `MoxelChart`'s doc comments.
    if fields.get(4)?.trim() != "0" || fields.get(5)?.trim() != "0" {
        return None;
    }
    let draw_empty = parse_moxel_chart_bool(fields.get(6)?)?;
    let time_scale = parse_gantt_time_scale(fields.get(7)?)?;
    // The same Gantt wrapper codes as the form chart reader and writer.
    let keep_scale_variant = match fields.get(8)?.trim() {
        "2" => "AllData",
        "3" => "Auto",
        _ => return None,
    };
    let fixed_variant_measure = moxel_gantt_time_measure(fields.get(9)?)?;
    let auto_full_interval = parse_moxel_chart_bool(fields.get(11)?)?;
    if fields.get(10)?.trim() != "1" {
        return None;
    }
    let full_interval_begin = parse_moxel_gantt_date(fields.get(12)?)?;
    let full_interval_end = parse_moxel_gantt_date(fields.get(13)?)?;
    let visual_begin = parse_moxel_gantt_date(fields.get(14)?)?;
    let interval_draw_type = match fields.get(15)?.trim() {
        "0" => "Flat",
        "3" => "Gradient",
        _ => return None,
    };
    // `noneVariantChars` (`3`), `noneVariantMeasure` (`Day`, code `30`),
    // `verticalStretch` (`None`), `showValueText` (`None`) and `extTitle`
    // (empty): literals, unvaried between the two records.
    if fields.get(16)?.trim() != "3"
        || fields.get(17)?.trim() != "30"
        || fields.get(18)?.trim() != "0"
        || fields.get(20)?.trim() != "0"
        || compact_moxel_chart_token(fields.get(21)?) != "{1,0}"
    {
        return None;
    }
    let vertical_scroll_enable = parse_moxel_chart_bool(fields.get(19)?)?;
    let outbound_color = parse_moxel_chart_color(fields.get(22)?)?;
    // `backIntervals` (`collection.ticks`/`ticks` both `0`): literal,
    // unvaried between the two records.
    let back_intervals = split_1c_braced_fields(fields.get(23)?, 0)?;
    if back_intervals.len() != 3
        || back_intervals[0].trim() != "3"
        || compact_moxel_chart_token(back_intervals[2]) != "{0,0}"
        || fields.get(24)?.trim() != "0"
    {
        return None;
    }
    let collection = split_1c_braced_fields(back_intervals[1], 0)?;
    if collection.len() != 3
        || collection[0].trim() != "0"
        || compact_moxel_chart_token(collection[1]) != "{1,0,0}"
    {
        return None;
    }
    let back_interval_ticks = collection[2].trim().parse::<u64>().ok()?;
    let links_color = parse_moxel_chart_color(fields.get(25)?)?;
    let links_line = parse_moxel_chart_line(fields.get(26)?)?;
    if links_line.width != 1 {
        return None;
    }
    // Member 30 can also be 0 in revision 19 (8.3.27.2214,
    // moxel-gantt-multiple-levels).
    if compact_moxel_chart_token(fields.get(27)?) != "{0,0,0}"
        || fields.get(29)?.trim() != "0"
        || !matches!(fields.get(30)?.trim(), "0" | "1")
    {
        return None;
    }
    // `showPointsText` is a real two-state field, not the literal `1` this
    // reader asserted: ten of the eleven records store `"1"` and publish
    // `<d3p1:showPointsText>Show</d3p1:showPointsText>`, and ERP УХ
    // 3.2.12.6's `Documents/ЗаказНаПроизводство/Templates/
    // ПФ_MXL_ДиаграммаГрафикаПроизводства` stores `"0"` and publishes
    // `Auto`. It was the only gate that record failed, and failing it cost
    // the whole drawing.
    let show_points_text = match fields.get(28)?.trim() {
        "1" => "Show",
        "0" => "Auto",
        _ => return None,
    };
    Some(MoxelGanttChart {
        chart,
        points_base_data: points.base_data,
        points_auto_text: points.auto_text,
        series_base_data: series.base_data,
        series_auto_text: series.auto_text,
        draw_empty,
        time_scale,
        back_interval_ticks,
        keep_scale_variant,
        fixed_variant_measure,
        auto_full_interval,
        full_interval_begin,
        full_interval_end,
        visual_begin,
        interval_draw_type,
        vertical_scroll_enable,
        outbound_color,
        links_color,
        show_points_text,
        tail,
        xml_2_22: false,
    })
}

/// Test-only entry point: parses a raw `{{11},{74,...}}` chart payload (the
/// text `parse_moxel_drawing` would pass as `fields.get(12)` for a kind-`10`
/// drawing whose type uuid is the plain `Chart`, not `GanttChart`) and
/// renders it back to the `<object xsi:type="d3p1:Chart">...</object>`
/// fragment `push_moxel_chart_xml` writes (the two-tab indent a `<drawing>`
/// element's child sits at). Exists so `tests.rs` can assert platform-proven
/// raw records round-trip to byte-identical native XML without exposing
/// `MoxelChart`'s private fields.
#[doc(hidden)]
pub fn parse_and_render_moxel_chart_for_test(text: &str) -> Option<String> {
    let chart = parse_moxel_chart(text, &BTreeMap::new())?;
    let mut xml = String::new();
    push_moxel_chart_xml(&mut xml, &chart);
    Some(xml)
}

/// Test-only entry point, `GanttChart`'s counterpart to
/// `parse_and_render_moxel_chart_for_test`: parses a raw `{19,...}` wrapper
/// payload (the text `parse_moxel_drawing` would pass as `fields.get(12)`
/// for a kind-`10` drawing whose type uuid is `GanttChart`) and renders it
/// back to the `<object xsi:type="d3p1:GanttChart">...</object>` fragment
/// `push_moxel_gantt_chart_xml` writes.
#[doc(hidden)]
pub fn parse_and_render_moxel_gantt_chart_for_test(text: &str) -> Option<String> {
    let gantt = parse_moxel_gantt_chart(text, &BTreeMap::new())?;
    let mut xml = String::new();
    push_moxel_gantt_chart_xml(&mut xml, &gantt);
    Some(xml)
}

fn parse_moxel_chart_series(fields: &[&str]) -> Option<MoxelChartSeries> {
    if fields.len() != 11
        || compact_moxel_chart_token(fields.get(8)?) != "{\"U\"}"
        || compact_moxel_chart_token(fields.get(9)?) != "{\"U\"}"
    {
        return None;
    }
    Some(MoxelChartSeries {
        id: parse_moxel_chart_usize(fields.get(7)?)?,
        color: parse_moxel_chart_color(fields.first()?)?,
        line: parse_moxel_chart_line(fields.get(1)?)?,
        marker: moxel_chart_marker(fields.get(2)?)?,
        text: parse_moxel_chart_localized(fields.get(3)?)?,
        str_is_changed: parse_moxel_chart_bool(fields.get(4)?)?,
        is_expand: parse_moxel_chart_bool(fields.get(5)?)?,
        is_indicator: parse_moxel_chart_bool(fields.get(6)?)?,
        color_priority: parse_moxel_chart_bool(fields.get(10)?)?,
    })
}

fn parse_moxel_chart_point(fields: &[&str]) -> Option<MoxelChartPoint> {
    if fields.len() != 11
        || compact_moxel_chart_token(fields.get(8)?) != "{\"U\"}"
        || compact_moxel_chart_token(fields.get(9)?) != "{\"U\"}"
    {
        return None;
    }
    let str_is_changed = parse_moxel_chart_bool(fields.get(1)?)?;
    Some(MoxelChartPoint {
        id: parse_moxel_chart_usize(fields.get(2)?)?,
        color: if str_is_changed {
            parse_moxel_chart_color(fields.get(3)?)?
        } else {
            "auto".to_string()
        },
        line: parse_moxel_chart_line(fields.get(4)?)?,
        marker: moxel_chart_marker(fields.get(5)?)?,
        text: parse_moxel_chart_localized(fields.first()?)?,
        str_is_changed,
        is_expand: parse_moxel_chart_bool(fields.get(6)?)?,
        is_indicator: parse_moxel_chart_bool(fields.get(7)?)?,
        color_priority: parse_moxel_chart_bool(fields.get(10)?)?,
    })
}

fn parse_moxel_chart_localized(text: &str) -> Option<Vec<MoxelLocalizedValue>> {
    let values = parse_moxel_localized_values(text)?;
    if values.len() > MAX_MOXEL_CHART_LOCALIZED_VALUES
        || values
            .iter()
            .any(|value| value.lang.len() + value.content.len() > MAX_MOXEL_CHART_BYTES)
    {
        return None;
    }
    Some(values)
}

fn parse_moxel_chart_color(text: &str) -> Option<String> {
    const BORDER_COLOR_UUID: &str = "48312c09-257f-4b29-b280-284dd89efc1e";

    let fields = split_1c_braced_fields(text, 0)?;
    if fields.first()?.trim() != "3" {
        return None;
    }
    let payload = split_1c_braced_fields(fields.get(2)?, 0)?;
    match fields.get(1)?.trim() {
        "4" if fields.len() == 3 && payload[..] == ["0"] => Some("auto".to_string()),
        // `-23` is new: native UT 11.5.27.75's
        // `Reports/СравнительныйАнализПоказателейРаботыМенеджеров/Templates/СравнительныйАнализМенеджеров`
        // stores its mandatory `realExSeriesData`'s colour as `{3,3,{-23}}`
        // and publishes `<d3p1:color>style:ToolTipBackColor</d3p1:color>` --
        // none of the pre-existing 13 chart records use this style colour.
        // `-10` is new: native UT 11.5.27.75's `GanttChart` template
        // `ДлительностьОтложенногоОбновления/ДиаграммаГанта` stores its
        // `timeScale`'s own `backColor` as `{3,3,{-10}}` and publishes
        // `<d3p1:backColor>style:FieldBackColor</d3p1:backColor>`.
        "3" if fields.len() == 3 && payload.len() == 1 => match payload.first()?.trim() {
            "-1" => Some("style:FormBackColor".to_string()),
            "-3" => Some("style:FormTextColor".to_string()),
            "-10" => Some("style:FieldBackColor".to_string()),
            // `-14` is new: `DataProcessors/АналитическийБланкСводнаяТаблица/
            // Templates/МакетФакторныйАнализВодопад` of ERP УХ 3.2.12.6
            // stores its `pointsScale`'s `labelColor` as `{3,3,{-14}}` and
            // publishes
            // `<d3p1:labelColor>style:FieldSelectionBackColor</d3p1:labelColor>`.
            "-14" => Some("style:FieldSelectionBackColor".to_string()),
            "-22" => Some("style:BorderColor".to_string()),
            "-23" => Some("style:ToolTipBackColor".to_string()),
            _ => None,
        },
        "0" if payload.len() == 1 => {
            if fields.len() == 3 {
                parse_moxel_direct_color(payload.first()?.trim())
            } else if fields.len() == 7
                && payload.first()?.trim() == "0"
                && fields
                    .get(6)?
                    .trim()
                    .eq_ignore_ascii_case(BORDER_COLOR_UUID)
            {
                Some("style:BorderColor".to_string())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// `ttlBorder`/`lgBorder`/`chBorder`'s own record: `{3,0,{0},<style>,<width>,
/// 0,<style item>}`, where `<style>` is `0` for `WithoutBorder` or `1` for
/// `Single` and `<width>` is the plain integer the XML publishes as the
/// `width` attribute.
///
/// The seventh member is a style-item identifier -- the same slot
/// `parse_moxel_chart_color`'s 7-field branch reads as the record's style
/// colour -- and the `<...Border>` element publishes nothing from it: the
/// colour it would name is written by the *adjacent*
/// `ttlBorderColor`/`lgBorderColor`/`chBorderColor` slot, an independent
/// token sitting next to this one. This reader used to demand one particular
/// identifier there and refused the whole chart otherwise, which is what
/// cost Документооборот КОРП 3.0.21.3 both of its `GanttChart` templates:
/// `Reports/ДлительностьОтложенногоОбновления/Templates/ДиаграммаГанта` and
/// `Reports/АнализЖурналаРегистрации/Templates/
/// ПродолжительностьРаботыРегламентныхЗаданий` store their `chBorder` as
/// `{3,0,{0},1,1,0,00000000-0000-0000-0000-000000000000}` and both publish
/// `<d3p1:chBorder width="1"><v8ui:style xsi:type="v8ui:ControlBorderType">
/// Single</v8ui:style></d3p1:chBorder>` -- the same two-member publication
/// `{3,0,{0},1,1,0,48312c09-…}` produces in the `labelsBorder` slot of those
/// same two documents and six more times in
/// `Reports/ДосьеКонтрагента/Templates/ФинансовыйАнализ`. Pairing every
/// stored 7-member `{3,0,{0},…}` record of the Документооборот templates
/// that publish a chart border against their published `width`/`style`
/// leaves the seventh member naming nothing either way, so what is required
/// here is its shape, not its value.
fn parse_moxel_chart_border(text: &str) -> Option<MoxelChartBorder> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 7
        || fields.first()?.trim() != "3"
        || fields.get(1)?.trim() != "0"
        || compact_moxel_chart_token(fields.get(2)?) != "{0}"
        || fields.get(5)?.trim() != "0"
        || parse_uuid_field(fields.get(6)?).is_none()
    {
        return None;
    }
    let style = match fields.get(3)?.trim() {
        "0" => "WithoutBorder",
        "1" => "Single",
        _ => return None,
    };
    let width = parse_moxel_chart_usize(fields.get(4)?)?;
    Some(MoxelChartBorder { width, style })
}

fn parse_moxel_chart_line(text: &str) -> Option<MoxelChartLine> {
    const SOLID_LINE_UUID: &str = "e5cabe59-d992-4d31-8086-3116931aff81";

    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 8
        || fields.first()?.trim() != "4"
        || fields.get(1)?.trim() != "0"
        || compact_moxel_chart_token(fields.get(2)?) != "{0}"
        || fields.get(3)?.trim() != "1"
        || fields.get(5)?.trim() != "0"
        || !fields.get(6)?.trim().eq_ignore_ascii_case(SOLID_LINE_UUID)
        || fields.get(7)?.trim() != "0"
    {
        return None;
    }
    Some(MoxelChartLine {
        width: parse_moxel_chart_usize(fields.get(4)?)?,
    })
}

/// The same line record `parse_moxel_chart_line` reads, but with member 3 --
/// the `ChartLineType` -- read rather than required to be `Solid`.
///
/// `МакетФакторныйАнализВодопад`'s `valuesScale` grid line stores
/// `{4,0,{0},2,1,0,e5cabe59-...,0}` and publishes
/// `<v8ui:style xsi:type="v8ui:ChartLineType">Dotted</v8ui:style>` -- the
/// same `1`/`Solid`, `2`/`Dotted` pair the form chart's own line reader
/// spells, and the only two codes either corpus carries.
fn parse_moxel_chart_styled_line(text: &str) -> Option<(usize, &'static str)> {
    const SOLID_LINE_UUID: &str = "e5cabe59-d992-4d31-8086-3116931aff81";

    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 8
        || fields.first()?.trim() != "4"
        || fields.get(1)?.trim() != "0"
        || compact_moxel_chart_token(fields.get(2)?) != "{0}"
        || fields.get(5)?.trim() != "0"
        || !fields.get(6)?.trim().eq_ignore_ascii_case(SOLID_LINE_UUID)
        || fields.get(7)?.trim() != "0"
    {
        return None;
    }
    let style = match fields.get(3)?.trim() {
        "1" => "Solid",
        "2" => "Dotted",
        _ => return None,
    };
    Some((parse_moxel_chart_usize(fields.get(4)?)?, style))
}

/// The orientation code a scale record carries, and the very same code
/// `post[1]` mirrors for the chart's own `xLabelsOrientation`.
///
/// `"2"` is `Auto`, which no block publishes. Evidence: over all 58 chart
/// records of the stand the code is a total function of the published
/// spelling -- 55 store `"2"` and publish no orientation at all, the two
/// `СравнительныйАнализМенеджеров` records store `"0"` and publish
/// `Horizontal`, and `МакетФакторныйАнализВодопад` stores `"1"` and
/// publishes `Vertical` -- and `post[1]` carries the same three values on the
/// same records for `xLabelsOrientation`. Seed `chartA-wf-lorient`, a
/// `МакетФакторныйАнализВодопад` copy with only
/// `<d3p1:labelOrientation>` flipped from `Vertical` to `Horizontal`, moves
/// exactly `post[1]`, the scale record's own slot and `tail[40]` together,
/// and flips both published spellings.
fn moxel_chart_labels_orientation(code: &str) -> Option<Option<&'static str>> {
    match code.trim() {
        "0" => Some(Some("Horizontal")),
        "1" => Some(Some("Vertical")),
        "2" => Some(None),
        _ => None,
    }
}

/// Palette codes, read off the same records that publish their names.
///
/// `14` is "none named". `0` (`Palette8`) is the two
/// `СравнительныйАнализМенеджеров` records, `13` (`Gradient`) and `1`
/// (`Palette32`, in the reference-bands slot) are
/// `МакетФакторныйАнализВодопад`; seeds `chartA-wf-cpal` and
/// `chartA-wf-rbpal` -- the same template with only one `<d3p1:colorPalette>`
/// changed to `Palette8` -- move exactly the corresponding code to `0`.
fn moxel_chart_palette_name(code: &str) -> Option<Option<&'static str>> {
    match code.trim() {
        "0" => Some(Some("Palette8")),
        "1" => Some(Some("Palette32")),
        "2" => Some(Some("Pastel")),
        "3" => Some(Some("Bright")),
        "13" => Some(Some("Gradient")),
        "14" => Some(None),
        _ => None,
    }
}

/// Palette codes carried by `post[0]` in legacy Chart `53` and `54`.
///
/// Verified against native 8.3.27.2214: code `1` maps to `Auto` (`None`) rather
/// than `Palette32`, while `0`/`2`/`3`/`13`/`14` match `moxel_chart_palette_name`.
fn moxel_chart_legacy_palette_name(code: &str) -> Option<Option<&'static str>> {
    if code.trim() == "1" {
        return Some(None);
    }
    moxel_chart_palette_name(code)
}

/// A chart colour that may name a configuration style item by uuid.
///
/// `parse_moxel_chart_color` answers the palette-index spellings
/// (`{3,3,{-14}}`) and the direct RGB ones; a colour the designer picked from
/// the configuration's own style items is stored as `{3,3,{0,<uuid>}}` and
/// published `style:<имя>`, which needs the document's object list.
/// `МакетФакторныйАнализВодопад` stores its `gradientPaletteStartColor` as
/// `{3,3,{0,b9576f61-d334-40df-b47e-804cd30ee4ba}}` -- the uuid of ERP УХ
/// 3.2.12.6's `StyleItems/ТекстИнформационнойНадписиИС` -- and publishes
/// `style:ТекстИнформационнойНадписиИС`.
fn parse_moxel_chart_color_with_refs(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    if let Some(color) = parse_moxel_chart_color(text) {
        return Some(color);
    }
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 3 || fields.first()?.trim() != "3" || fields.get(1)?.trim() != "3" {
        return None;
    }
    let payload = split_1c_braced_fields(fields.get(2)?, 0)?;
    if payload.len() != 2 || payload.first()?.trim() != "0" {
        return None;
    }
    moxel_style_ref_for_uuid(&parse_uuid_field(payload.get(1)?.trim())?, object_refs)
}

fn parse_moxel_chart_palette(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<MoxelChartPalette> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 6
        || fields.first()?.trim() != "0"
        || compact_moxel_chart_token(fields.get(3)?) != "{3,4,{0}}"
        || fields.get(4)?.trim() != "0"
        || fields.get(5)?.trim() != "0"
    {
        return None;
    }
    let name = moxel_chart_palette_name(fields.get(1)?)?;
    let start = fields.get(2)?;
    let gradient_start_color = if compact_moxel_chart_token(start) == "{3,4,{0}}" {
        None
    } else {
        Some(parse_moxel_chart_color_with_refs(start, object_refs)?)
    };
    Some(MoxelChartPalette {
        name,
        gradient_start_color,
    })
}

/// The `titleArea` every scale record of the stand carries, in the two
/// spellings the 174 records of the corpus use: 153 name the shared border
/// uuid in the title area's own border record and 21 (all of them
/// `ФинансовыйАнализ` value scales) leave it nil. The two publish the same
/// `<d3p1:titleArea>` byte for byte -- the published `<d3p1:border>` carries
/// only the width and the style -- so the member is accepted in both
/// spellings and nothing downstream depends on which.
const MOXEL_CHART_SCALE_TITLE_AREAS: [&str; 2] = [
    "{1,4,0.5,0.5,{7,3,0,1,100},{3,4,{0}},{3,4,{0}},1,\
{3,0,{0},0,1,0,48312c09-257f-4b29-b280-284dd89efc1e},{3,4,{0}},4,2,0}",
    "{1,4,0.5,0.5,{7,3,0,1,100},{3,4,{0}},{3,4,{0}},1,\
{3,0,{0},0,1,0,00000000-0000-0000-0000-000000000000},{3,4,{0}},4,2,0}",
];

/// One scale record, member by member.
///
/// Layout, with `g` = 1 when member 8 declares a grid-line record and 0
/// otherwise: `2,0,0,2,{1,0},<titleArea>,<gridLinesShowMode>,0,<g>,`
/// `[<gridLine>],{3,4,{0}},<labelFont>,<labelColor>,<labelOrientation>,`
/// `<labelFormat>,0,{3,4,{0}},0,0,0,0,0,0` -- 22 members, 23 with the grid
/// line. Every published child reads its own member, and the block itself is
/// published exactly when at least one of them is off its default.
///
/// Evidence: all 58 chart records of the stand paired against the block of
/// the same `Template.xml`, plus twelve one-element seed variants of
/// `МакетФакторныйАнализВодопад`. Over the corpus `pointsScale` takes three
/// shapes (55 records entirely default and publishing nothing; the two
/// `СравнительныйАнализМенеджеров` records with orientation `Horizontal`
/// alone; the waterfall with a label font, a label colour and `Vertical`),
/// and `valuesScale` five (10 default and silent; 7 with
/// `gridLinesShowMode Show` and no grid-line record; 20 with a `labelFormat`
/// alone, in four distinct spellings; the waterfall with `Show`, a `Dotted`
/// grid line and a label font). `chartA-wf-vsgrid` -- the waterfall with only
/// `<d3p1:gridLinesShowMode>` changed to `DontShow` -- moves member 6 to
/// `"1"` and nothing else in the record.
fn parse_moxel_chart_scale(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<MoxelChartScale> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.first()?.trim() != "2"
        || fields.get(1)?.trim() != "0"
        || fields.get(2)?.trim() != "0"
        || fields.get(3)?.trim() != "2"
        || compact_moxel_chart_token(fields.get(4)?) != "{1,0}"
        || !MOXEL_CHART_SCALE_TITLE_AREAS
            .contains(&compact_moxel_chart_token(fields.get(5)?).as_str())
        || fields.get(7)?.trim() != "0"
    {
        return None;
    }
    let grid_lines_show_mode = match fields.get(6)?.trim() {
        "0" => Some("Show"),
        "1" => Some("DontShow"),
        "2" => None,
        _ => return None,
    };
    let has_grid_line = match fields.get(8)?.trim() {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let grid = usize::from(has_grid_line);
    if fields.len() != 22 + grid {
        return None;
    }
    let grid_line = if has_grid_line {
        Some(parse_moxel_chart_styled_line(fields.get(9)?)?)
    } else {
        None
    };
    if compact_moxel_chart_token(fields.get(9 + grid)?) != "{3,4,{0}}"
        || fields.get(14 + grid)?.trim() != "0"
        || compact_moxel_chart_token(fields.get(15 + grid)?) != "{3,4,{0}}"
        || (16 + grid..22 + grid)
            .any(|index| fields.get(index).is_none_or(|field| field.trim() != "0"))
    {
        return None;
    }
    let label_font = match compact_moxel_chart_token(fields.get(10 + grid)?).as_str() {
        "{7,3,0,1,100}" => None,
        _ => Some(parse_masked_font(fields.get(10 + grid)?, &BTreeMap::new())?),
    };
    let label_color = if compact_moxel_chart_token(fields.get(11 + grid)?) == "{3,4,{0}}" {
        None
    } else {
        Some(parse_moxel_chart_color_with_refs(
            fields.get(11 + grid)?,
            object_refs,
        )?)
    };
    let label_orientation = moxel_chart_labels_orientation(fields.get(12 + grid)?)?;
    let label_format = parse_moxel_chart_localized(fields.get(13 + grid)?)?;
    Some(MoxelChartScale {
        grid_lines_show_mode,
        grid_line,
        label_font,
        label_color,
        label_orientation,
        label_format,
    })
}

fn moxel_chart_marker(text: &str) -> Option<&'static str> {
    match text.trim() {
        "0" => Some("None"),
        "1" => Some("Rect"),
        "2" => Some("Circle"),
        "3" => Some("Rhomb"),
        // Code 4 is `Auto`. Evidence: the six legend-list entries of the
        // stand that publish `<d3p1:marker>Auto</d3p1:marker>` -- the extra
        // series of the five `ДлительностьОтложенногоОбновления/
        // ДиаграммаГанта` copies and of `МакетФакторныйАнализВодопад`,
        // plus series 10792 and 10793 of `ДиагностикаОтчетности_Подсказки`
        // -- all spell it, and no entry that publishes a named marker does.
        "4" => Some("Auto"),
        _ => None,
    }
}

fn parse_moxel_chart_gauge_bands(text: &str) -> Option<Vec<MoxelChartGaugeBand>> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.first()?.trim() != "1" {
        return None;
    }
    let count = parse_moxel_chart_usize(fields.get(1)?)?;
    if count > MAX_MOXEL_CHART_POINTS
        || fields.len() != count.checked_add(4)?
        || fields.get(count + 2)?.trim() != "0"
        || fields.get(count + 3)?.trim() != "0"
    {
        return None;
    }
    let mut bands = Vec::with_capacity(count);
    for item in fields.iter().skip(2).take(count) {
        let item = split_1c_braced_fields(item, 0)?;
        if item.len() != 12
            || item.first()?.trim() != "3"
            || normalize_moxel_chart_decimal(item.get(1)?)?
                != normalize_moxel_chart_decimal(item.get(10)?)?
            || normalize_moxel_chart_decimal(item.get(2)?)?
                != normalize_moxel_chart_decimal(item.get(11)?)?
        {
            return None;
        }
        bands.push(MoxelChartGaugeBand {
            begin: normalize_moxel_chart_decimal(item.get(1)?)?,
            end: normalize_moxel_chart_decimal(item.get(2)?)?,
            back_color: parse_moxel_chart_color(item.get(3)?)?,
            text: parse_moxel_chart_localized(item.get(4)?)?,
            tooltip: parse_moxel_chart_localized(item.get(5)?)?,
        });
    }
    Some(bands)
}

fn parse_moxel_chart_data_item(
    value: &str,
    value_info: &str,
    tooltip: &str,
) -> Option<MoxelChartDataItem> {
    let typed = split_1c_braced_fields(value, 0)?;
    if typed.len() != 2 || compact_moxel_chart_token(value_info) != "{\"U\"}" {
        return None;
    }
    // The stored value names its own type, and `"N"` was not the only one it
    // ever names. Over the 422 data items of the stand's 58 chart records,
    // the 47 `{"N",…}` publish `xsi:type="xs:decimal"` with their number and
    // the 375 `{"S",…}` publish `xsi:type="xs:string"`, self-closed on
    // exactly the 235 whose stored string is empty and carrying the text on
    // the other 140 -- no exception. `DataProcessors/
    // ДокументооборотСКонтролирующимиОрганами/Templates/
    // ДиагностикаОтчетности_Подсказки` is the string case: demanding `"N"`
    // refused all 375 of its items and, by construction, the whole chart.
    match parse_1c_string(typed.first()?)?.as_str() {
        "N" => Some(MoxelChartDataItem {
            value_type: "xs:decimal",
            value: normalize_moxel_chart_decimal(typed.get(1)?)?,
            value_is_empty: false,
            tooltip: parse_1c_string(tooltip)?,
        }),
        "S" => {
            let text = parse_1c_string(typed.get(1)?)?;
            Some(MoxelChartDataItem {
                value_type: "xs:string",
                value_is_empty: text.is_empty(),
                value: text,
                tooltip: parse_1c_string(tooltip)?,
            })
        }
        _ => None,
    }
}

fn parse_moxel_chart_axis(text: &str) -> Option<MoxelChartAxis> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 5 || fields.first()?.trim() != "0" {
        return None;
    }
    let range = split_1c_braced_fields(fields.get(2)?, 0)?;
    if range.len() != 5
        || range.first()?.trim() != "0"
        || range.get(1)?.trim() != "1"
        || range.get(3)?.trim() != "1"
    {
        return None;
    }
    let base = normalize_moxel_chart_decimal(fields.get(1)?)?;
    let min = normalize_moxel_chart_decimal(range.get(2)?)?;
    let max = normalize_moxel_chart_decimal(range.get(4)?)?;
    Some(MoxelChartAxis {
        base_value: (base != "0").then_some(base),
        min_value: (min != "0").then_some(min),
        max_value: (max != "0").then_some(max),
        // The two limit-detection flags. Only `0` and `2` are stored, and the
        // element appears for exactly the axes that store `2`: over the 26
        // axis records of the corpus's 13 charts, the 6 that store `2` in the
        // maximum's slot are the 6 publishing `maxValueDetectionMethod` and the
        // 5 that store `2` in the minimum's are the 5 publishing
        // `minValueDetectionMethod`, all in ДосьеКонтрагента/ФинансовыйАнализ.
        // A third value is not this reader's case.
        max_detection: moxel_chart_axis_detection(fields.get(3)?)?,
        min_detection: moxel_chart_axis_detection(fields.get(4)?)?,
    })
}

fn moxel_chart_axis_detection(text: &str) -> Option<bool> {
    match text.trim() {
        "0" => Some(false),
        "2" => Some(true),
        _ => None,
    }
}

fn parse_moxel_chart_rectangle(fields: &[&str]) -> Option<MoxelChartRectangle> {
    if fields.len() != 4 {
        return None;
    }
    Some(MoxelChartRectangle {
        left: normalize_moxel_chart_decimal(fields.first()?)?,
        right: normalize_moxel_chart_decimal(fields.get(2)?)?,
        top: normalize_moxel_chart_decimal(fields.get(1)?)?,
        bottom: normalize_moxel_chart_decimal(fields.get(3)?)?,
    })
}

/// `tail[13]` (`isShowLegend`), `tail[42]` (`scaleColor`), `tail[44]`
/// (`isAutoPointName`), `tail[72]`/`tail[75]` (`gaugeThickness`/
/// `gaugeBushThickness`) are read dynamically by the caller, not asserted
/// here as literals: they are the fields the target record (see
/// `parse_moxel_chart`) diverges on from the 13 pre-existing corpus records.
///
/// `tail[84]`, `tail[86]` and `tail[87]` are left unvalidated (removed from
/// the table below, not merely unread): a hand-built seed that clears
/// `<d3p1:legendPlacement>` back to `None` (matching the corpus) reproduces
/// every literal below unchanged **except** these three, which hold real
/// decimal values under `UseCoordinates` and the corpus's `"0"` under
/// `None` -- a design-time legend/plot-area rectangle no XML element
/// publishes (`legendPlacement` is written as a bare enum, no coordinates).
/// `tail[88]`/`tail[89]` do the same two-value flip (`"1","1"` under `None`,
/// `"0","0"` under `UseCoordinates`) and are asserted dynamically below,
/// keyed off `is_show_legend` since every observation so far has the two
/// moving together.
/// Indices `12`, `14`, `16`, `18`, `20`, `31..34` and `65`/`81` used to sit in
/// this function's literal table too, before `isShowTitle`,
/// `ttlBorder`/`lgBorder`/`chBorder`, `transparent`, `ttlFont`/`legFont`/
/// `chFont` and `legendScrollEnable`/`animation` became real fields (see
/// `parse_moxel_chart`) -- the two `GanttChart` templates each diverge from
/// the pre-existing corpus's shared default at a different subset of them,
/// which a single hard-coded literal cannot spell for both at once.
/// The `tail` slots of the chart colours `MoxelChart::front_colors` holds.
const MOXEL_CHART_FRONT_COLOR_SLOTS: [usize; 8] = [8, 21, 23, 25, 27, 28, 29, 30];

fn validate_moxel_chart_v74_front(tail: &[&str]) -> Option<()> {
    // `tail[40]` was a literal `"0"` and is not one:
    // `МакетФакторныйАнализВодопад` stores `"1"`. It is also not
    // `xLabelsOrientation`, whatever its neighbourhood suggests -- `"0"`
    // covers both the 55 records that publish `Auto` and the two
    // `СравнительныйАнализМенеджеров` records that publish `Horizontal`,
    // while `post[1]` separates all three spellings exactly. Nothing in the
    // corpus names it, so it is checked for being one of the two values
    // observed and nothing more.
    if !matches!(tail.get(40)?.trim(), "0" | "1") {
        return None;
    }
    let expected = [
        (3, "0"),
        (4, "\", \""),
        (6, "{1,0}"),
        (7, "{1,0}"),
        (9, "0"),
        (10, "0"),
        (26, "0"),
        (41, "{4,0,{0},1,1,0,e5cabe59-d992-4d31-8086-3116931aff81,0}"),
        (45, "0"),
        (47, "30"),
        (48, "1"),
        (51, "0"),
        (52, "0"),
        (53, "1"),
        (54, "0"),
        (55, "0"),
        (56, "0"),
        (57, "0"),
        (58, "1"),
        (59, "1"),
        (60, "2"),
        (61, "{1,0}"),
        (62, "1"),
        (63, "0"),
        (64, "0"),
        (66, "{3,0,{169}}"),
        (67, "0"),
        (68, "0"),
        (70, "0"),
        (71, "180"),
        (73, "1"),
        (74, "0"),
        (76, "{3,0,{11119017}}"),
        (94, "0"),
        (97, "\"\""),
        (98, "0"),
    ];
    if !expected.iter().all(|(index, value)| {
        tail.get(*index)
            .is_some_and(|slot| compact_moxel_chart_token(slot) == *value)
    }) {
        return None;
    }
    // `tail[82..94]` holds the twelve rectangle floats (`elementsChart`,
    // `elementsLegend`, `elementsTitle`): read directly in versions `53`/`54`
    // and retained as a design-time geometry cache in `67`+. Only existence is
    // required here (legacy versions parse all twelve with
    // `parse_moxel_chart_rectangle`).
    for index in 82..94 {
        tail.get(index)?;
    }
    Some(())
}

/// `post`'s fixed prefix (indices `0..=22`, unaffected by `series_count` or
/// `point_count`: proven identical, slot for slot, by both the `series_count
/// == 1` corpus and every `series_count == 0` seed observation).
///
/// `post[0]`/`post[1]` and `post[7..10)` are two independent, unrelated
/// gates, both pinned down by controlled seed pairs that toggle exactly one
/// XML element each against the same base record:
///
/// * `post[0]` and `post[1]` are not a two-state gate: `post[0]` is the
///   document's colour-palette code and `post[1]` the labels-orientation
///   code, each mirroring the slot its own block already carries
///   (`post[rectangle_start + 16]` member 1 and `pointsScale`'s orientation
///   member). They are read, not asserted, and this validator only requires
///   that each mirror agrees with its own block -- see `color_palette` and
///   `x_labels_orientation` in `parse_moxel_chart`.
/// * `post[7..10)` (`"1","1","1"` vs `"0","0","0"`) is
///   `titleIsInit`/`legendIsInit`/`chartIsInit` -- see `is_title_init` et
///   al. in `parse_moxel_chart`. A seed that only flips those three XML
///   booleans to `true` (leaving `pointsScale` etc. untouched) flips
///   `post[7..10)` to `"1","1","1"`.
fn validate_moxel_chart_legacy_post_prefix(
    post: &[&str],
    is_title_init: bool,
    has_v54_tail: bool,
) -> Option<()> {
    let trio = if is_title_init { "1" } else { "0" };
    let expected = [
        (2, "{7,3,0,1,100}"),
        (3, "1"),
        (4, "{3,4,{0}}"),
        (5, "{3,0,{0},1,1,0,48312c09-257f-4b29-b280-284dd89efc1e}"),
        (6, "{3,4,{0}}"),
        (7, trio),
        (8, trio),
        (9, trio),
        (10, "0"),
        (16, "{4,0,{0},1,1,0,e5cabe59-d992-4d31-8086-3116931aff81,0}"),
        (17, "{3,0,{0}}"),
    ];
    if !expected.iter().all(|(index, value)| {
        post.get(*index)
            .is_some_and(|slot| compact_moxel_chart_token(slot) == *value)
    }) {
        return None;
    }
    parse_moxel_chart_usize(post.get(18)?)?;
    parse_moxel_chart_usize(post.get(19)?)?;
    if has_v54_tail && post.get(22)?.trim() != MOXEL_NIL_UUID {
        return None;
    }
    Some(())
}

fn validate_moxel_chart_v74_post_prefix(post: &[&str], is_title_init: bool) -> Option<()> {
    let trio = if is_title_init { "1" } else { "0" };
    // `post[20]` is where `elements_is_init` itself is read from (see
    // `parse_moxel_chart`), so it is not re-checked here.
    let expected = [
        (2, "{7,3,0,1,100}"),
        (3, "1"),
        (4, "{3,4,{0}}"),
        (5, "{3,0,{0},1,1,0,48312c09-257f-4b29-b280-284dd89efc1e}"),
        (6, "{3,4,{0}}"),
        (7, trio),
        (8, trio),
        (9, trio),
        (10, "0"),
        (16, "{4,0,{0},1,1,0,e5cabe59-d992-4d31-8086-3116931aff81,0}"),
        (17, "{3,0,{0}}"),
        (18, "2"),
        (19, "255"),
        (22, "00000000-0000-0000-0000-000000000000"),
    ];
    expected
        .iter()
        .all(|(index, value)| {
            post.get(*index)
                .is_some_and(|slot| compact_moxel_chart_token(slot) == *value)
        })
        .then_some(())
}

/// The scale-item id-list pair right after `post[22]`: `post[23]` is their
/// shared count `N`, followed by `N` records `{0,<id>,0}` naming each scale
/// item, then `N` records `{0,0}` and one trailing `"0"`.
///
/// Evidence: a hand-built seed's empty chart (`series_count == 0`) reads `N
/// == 1`; adding one real series (`series_count == 1`, matching the
/// pre-existing 13-record corpus) inserts exactly one `{0,2,0}`/`{0,0}` pair
/// here and nothing else changes at this position, so `N = 1 +
/// series_count`. This reader does not attempt to name what the id refers to:
/// no observation ties it to anything the native XML publishes (the whole
/// list sits between `multiStageLinkColor` and `valuesAxis`, both of which
/// are unaffected by it), so it is read as a positional record, not
/// interpreted.
///
/// The id is required in form only. Demanding the *value* `k + 1` was a
/// literal fitted to records whose scale items happen to have been created in
/// one unbroken run: ERP УХ 3.2.12.6's `DataProcessors/
/// ДокументооборотСКонтролирующимиОрганами/Templates/
/// ДиагностикаОтчетности_Подсказки` stores `{0,1,0}` and then
/// `{0,10719,0}`...`{0,10793,0}` -- the ids of its own 75 series, which the
/// record also spells one by one in its `realSeriesData` run and in
/// `seriesCurId`.
fn validate_moxel_chart_v74_scale_id_list(
    post: &[&str],
    series_count: usize,
    id_count: usize,
) -> Option<()> {
    let n_scale = series_count.checked_add(1)?;
    if id_count != 0 && id_count != series_count && id_count != n_scale {
        return None;
    }
    if id_count.checked_add(n_scale)? > post.len() {
        return None;
    }
    for k in 0..id_count {
        let record = split_1c_braced_fields(post.get(24usize.checked_add(k)?)?, 0)?;
        if record.len() != 3
            || record.first()?.trim() != "0"
            || record.get(1)?.trim().parse::<usize>().is_err()
            || record.get(2)?.trim() != "0"
        {
            return None;
        }
    }
    let zero_pairs_start = 24usize.checked_add(id_count)?;
    for k in 0..n_scale {
        let index = zero_pairs_start.checked_add(k)?;
        if compact_moxel_chart_token(post.get(index)?) != "{0,0}" {
            return None;
        }
    }
    (post.get(zero_pairs_start.checked_add(n_scale)?)?.trim() == "0").then_some(())
}

/// The fixed literals between the axes and the per-scale legend list,
/// relative to `axes_position` (the `post` index of `valuesAxis`): ten
/// literals, three unread blocks this reader does not interpret (no
/// observation ties them to anything the native XML publishes either -- see
/// `validate_moxel_chart_v74_scale_id_list`), then five more literals.
/// Positions only, proven identical at every `series_count`/`point_count`
/// combination observed so far.
fn validate_moxel_chart_v74_post_axes_tail(post: &[&str], axes_position: usize) -> Option<()> {
    let expected = [
        (2usize, "0"),
        (3, "0"),
        (4, "2"),
        (5, "-2"),
        (6, "1"),
        (7, "10"),
        (8, "1"),
        (9, "20"),
        (10, "0"),
        (11, "0"),
        (15, "0"),
        (16, "0"),
        // `axes_position + 17` was a literal `{3,4,{0}}` and is not one: it
        // mirrors the colour-palette record's own gradient start colour, and
        // `МакетФакторныйАнализВодопад` stores its style reference there.
        // `parse_moxel_chart` reads it and requires the mirror to agree with
        // the palette record.
        (18, "{3,4,{0}}"),
        (19, "0"),
    ];
    expected
        .iter()
        .all(|(offset, value)| {
            axes_position
                .checked_add(*offset)
                .and_then(|index| post.get(index))
                .is_some_and(|slot| compact_moxel_chart_token(slot) == *value)
        })
        .then_some(())
}

/// Check the window before the rectangles. Its first two entries are layout
/// cache values. The final three are the plot, legend and title placements.
fn validate_moxel_chart_v74_rectangle_check(post: &[&str], rectangle_start: usize) -> Option<()> {
    (1..=5usize)
        .all(|back_from| {
            rectangle_start
                .checked_sub(back_from)
                .and_then(|index| post.get(index))
                .is_some()
        })
        .then_some(())
}

fn validate_moxel_chart_v74_post(
    post: &[&str],
    series_count: usize,
    id_count: usize,
    is_title_init: bool,
    axes_position: usize,
    rectangle_start: usize,
) -> Option<()> {
    validate_moxel_chart_v74_post_prefix(post, is_title_init)?;
    validate_moxel_chart_v74_scale_id_list(post, series_count, id_count)?;
    validate_moxel_chart_v74_post_axes_tail(post, axes_position)?;
    validate_moxel_chart_v74_rectangle_check(post, rectangle_start)
}

fn parse_moxel_chart_bool(text: &str) -> Option<bool> {
    match text.trim() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

fn parse_moxel_chart_usize(text: &str) -> Option<usize> {
    text.trim().parse::<usize>().ok()
}

fn compact_moxel_chart_token(text: &str) -> String {
    let mut compact = String::with_capacity(text.len());
    let mut quoted = false;
    let mut chars = text.trim().chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            compact.push(ch);
            if quoted && chars.peek() == Some(&'"') {
                compact.push(chars.next().unwrap_or('"'));
            } else {
                quoted = !quoted;
            }
        } else if quoted || !ch.is_whitespace() {
            compact.push(ch);
        }
    }
    compact
}

pub fn normalize_moxel_chart_decimal(text: &str) -> Option<String> {
    let value = text.trim();
    if value.is_empty() || value.len() > MAX_MOXEL_CHART_DECIMAL_BYTES {
        return None;
    }
    let (negative, unsigned) = value
        .strip_prefix('-')
        .map_or((false, value), |rest| (true, rest));
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).map_or(
        Some((unsigned, 0i64)),
        |(mantissa, exponent)| {
            let exponent = exponent.parse::<i64>().ok()?;
            (exponent.unsigned_abs() <= MAX_MOXEL_CHART_DECIMAL_EXPONENT)
                .then_some((mantissa, exponent))
        },
    )?;
    let mut digits = String::new();
    let mut fractional_digits = 0usize;
    let mut decimal_seen = false;
    for ch in mantissa.chars() {
        if ch == '.' && !decimal_seen {
            decimal_seen = true;
        } else if ch.is_ascii_digit() {
            digits.push(ch);
            if decimal_seen {
                fractional_digits += 1;
            }
        } else {
            return None;
        }
    }
    if digits.is_empty() {
        return None;
    }
    let decimal_position = i64::try_from(digits.len())
        .ok()?
        .checked_sub(i64::try_from(fractional_digits).ok()?)?
        .checked_add(exponent)?;
    let unsigned_output_len = if decimal_position <= 0 {
        2usize
            .checked_add(usize::try_from(decimal_position.unsigned_abs()).ok()?)?
            .checked_add(digits.len())?
    } else {
        let decimal_position = usize::try_from(decimal_position).ok()?;
        if decimal_position >= digits.len() {
            decimal_position
        } else {
            digits.len().checked_add(1)?
        }
    };
    let output_len = unsigned_output_len.checked_add(usize::from(negative))?;
    if output_len > MAX_MOXEL_CHART_DECIMAL_BYTES {
        return None;
    }
    let mut normalized = if decimal_position <= 0 {
        format!(
            "0.{}{}",
            "0".repeat(usize::try_from(decimal_position.unsigned_abs()).ok()?),
            digits
        )
    } else if usize::try_from(decimal_position).ok()? >= digits.len() {
        let zeros = usize::try_from(decimal_position).ok()? - digits.len();
        format!("{digits}{}", "0".repeat(zeros))
    } else {
        let position = usize::try_from(decimal_position).ok()?;
        format!("{}.{}", &digits[..position], &digits[position..])
    };
    if normalized.contains('.') {
        while normalized.ends_with('0') {
            normalized.pop();
        }
        if normalized.ends_with('.') {
            normalized.pop();
        }
    }
    while normalized.len() > 1
        && normalized.starts_with('0')
        && normalized.as_bytes().get(1) != Some(&b'.')
    {
        normalized.remove(0);
    }
    if negative && normalized != "0" {
        normalized.insert(0, '-');
    }
    (normalized.len() <= MAX_MOXEL_CHART_DECIMAL_BYTES).then_some(normalized)
}

pub fn moxel_chart_fraction_to_percent(text: &str) -> Option<String> {
    let value = normalize_moxel_chart_decimal(text)?;
    normalize_moxel_chart_decimal(&format!("{value}e2"))
}

pub fn parse_moxel_default_format_width(fields: &[&str], column_count: usize) -> Option<usize> {
    let shapes = root_shapes(fields);
    // A column width is `{128, width}`, the extended one `{161, 0, 0, width}`.
    let may_be_width = |index: usize| {
        root_shape_allows(shapes.as_deref(), index, |shape| {
            shape.len == 2 && shape.leads_with(128)
        })
    };
    if let Some((table_index, slots)) =
        parse_moxel_equal_width_only_format_table(fields, column_count)
        && slots.iter().any(|slot| slot.is_none())
        && let Some(width) = (0..table_index)
            .rev()
            .filter(|index| may_be_width(*index))
            .find_map(|index| parse_moxel_column_width(fields[index]))
    {
        return Some(width);
    }
    let widths = (0..fields.len())
        .filter(|index| may_be_width(*index))
        .filter_map(|index| parse_moxel_column_width(fields[index]))
        .collect::<Vec<_>>();
    if widths.len() <= column_count {
        return (0..fields.len())
            .filter(|index| {
                root_shape_allows(shapes.as_deref(), *index, |shape| {
                    shape.len == 4 && shape.leads_with(161)
                })
            })
            .find_map(|index| parse_moxel_extended_default_format_width(fields[index]))
            .or_else(|| {
                fields
                    .iter()
                    .take(8)
                    .find_map(|field| parse_moxel_leading_default_format_width_129(field))
            });
    }
    widths.first().copied().or_else(|| {
        fields
            .iter()
            .take(8)
            .find_map(|field| parse_moxel_leading_default_format_width_129(field))
    })
}

pub fn parse_moxel_extended_default_format_width(text: &str) -> Option<usize> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 4
        || fields.first()?.trim() != "161"
        || fields.get(1)?.trim() != "0"
        || fields.get(2)?.trim() != "0"
    {
        return None;
    }
    fields.get(3)?.trim().parse::<usize>().ok()
}

pub fn parse_moxel_leading_default_format_width_129(text: &str) -> Option<usize> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 3 || fields.first()?.trim() != "129" || fields.get(1)?.trim() != "0" {
        return None;
    }
    fields.get(2)?.trim().parse::<usize>().ok()
}

/// The leading default-format record, as `(width, font)`.
///
/// Its leading value is the format member mask. 129 names font slot 0 and width
/// slot 7, 161 names those two and the border-colour slot in between, so both
/// shapes carry a font member next to the width, and the platform publishes
/// that font reference whenever it writes this default format out as a
/// `<format>`.
///
/// Evidence (1С:УТ 11.5.27.75): 45 spreadsheet templates carry the 129 record
/// and 11 carry the 161 record; the font member is slot 0 in all 56. Of those,
/// 35 materialize the record as the document's trailing `<format>`, and the
/// platform writes `<font>0</font>` before that `<width>` in all 35. The rest
/// resolve their default format to an entry of the written table instead and
/// are left alone by the width filter at the call site.
pub fn parse_moxel_leading_default_format_record(text: &str) -> Option<(usize, usize)> {
    let fields = split_1c_braced_fields(text, 0)?;
    let font = fields.get(1)?.trim().parse::<usize>().ok()?;
    match fields.first()?.trim() {
        "129" if fields.len() == 3 => Some((fields.get(2)?.trim().parse::<usize>().ok()?, font)),
        "161" if fields.len() == 4 && fields.get(2)?.trim() == "0" => {
            Some((fields.get(3)?.trim().parse::<usize>().ok()?, font))
        }
        _ => None,
    }
}

/// One descriptor of a cell's declared value type.
#[derive(Clone, PartialEq, Eq)]
pub enum MoxelValueTypeItem {
    Boolean,
    String {
        length: usize,
        allowed_length: &'static str,
    },
    Number {
        digits: usize,
        fraction_digits: usize,
        allowed_sign: &'static str,
    },
    Date {
        fractions: &'static str,
    },
    /// A configuration object reference, already rendered as its QName local
    /// part (`DocumentRef.РаспределениеНДС`).
    ConfigRef(String),
    ConfigTypeSet(&'static str),
    /// A type the configuration does not name: published by identity.
    TypeId(String),
}

/// A cell's declared value type, as carried by the document's own type table.
///
/// A `Pattern` declares its own descriptor count: it carries as many
/// descriptors as it has members past the `"Pattern"` head. Zero descriptors
/// is the empty `<valueType/>`; one is the common shape; more than one is the
/// composite type published as a run of `<v8:Type>` followed by the
/// qualifiers.
#[derive(Clone, PartialEq, Eq)]
pub struct MoxelValueType {
    pub items: Vec<MoxelValueTypeItem>,
}

/// Decodes the document's value-type table.
///
/// Shape: a count-prefixed run of root fields, each `{"Pattern", {descriptor}}`.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 MOXCEL spreadsheet templates):
/// 53 documents carry the table and the descriptors collapse onto 36 distinct
/// shapes. Rendering every one of them through the rules below and comparing
/// against the published `<valueType>` blocks reproduces all 53 documents
/// exactly, with the qualifier defaults confirmed by the bare forms: `{"S"}` is
/// `Length 0`/`Variable`, `{"N"}` is `Digits 0`/`FractionDigits 0`/`Any`, and a
/// `Pattern` with no descriptor at all is the empty `<valueType/>`.
///
/// A descriptor outside these shapes refuses the whole table rather than
/// letting some formats publish a type and others silently drop theirs.
pub fn parse_moxel_value_types(
    fields: &[&str],
    generated_types: &BTreeMap<String, String>,
    builtin_type_reference: BuiltinTypeReference,
) -> Vec<MoxelValueType> {
    let shapes = root_shapes(fields);
    for (start, count_field) in fields.iter().enumerate() {
        let count = match shapes
            .as_deref()
            .map(|shapes| shapes.shapes[start].scalar_usize())
        {
            Some(Err(()) | Ok(Some(0))) => continue,
            Some(Ok(Some(count))) => count,
            Some(Ok(None)) | None => {
                let Some(count) = parse_moxel_canonical_positive_count(count_field) else {
                    continue;
                };
                count
            }
        };
        if count > MAX_MOXEL_VALUE_TYPES {
            continue;
        }
        let Some(entries) = fields.get(start + 1..start + 1 + count) else {
            continue;
        };
        // An entry that opens with `{"Pattern"` leads with no integer.
        if let Some(shapes) = shapes.as_deref()
            && !shapes.shapes[start + 1..start + 1 + count]
                .iter()
                .all(|shape| shape.head == OTHER_HEAD)
        {
            continue;
        }
        if !entries
            .iter()
            .all(|entry| entry.trim_start().starts_with("{\"Pattern\""))
        {
            continue;
        }
        return entries
            .iter()
            .map(|entry| parse_moxel_value_type(entry, generated_types, builtin_type_reference))
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default();
    }
    Vec::new()
}

const MAX_MOXEL_VALUE_TYPES: usize = 2048;

pub fn parse_moxel_value_type(
    text: &str,
    generated_types: &BTreeMap<String, String>,
    builtin_type_reference: BuiltinTypeReference,
) -> Option<MoxelValueType> {
    let fields = split_1c_braced_fields(text, 0)?;
    if unquote_moxel_string(fields.first()?)? != "Pattern" {
        return None;
    }
    // A `Pattern` declares its own descriptor count by its member count. No
    // descriptor is the empty type, not a broken entry:
    // `Documents/ЛистКассовойКниги/Templates/ПФ_MXL_ЛистКассовойКниги` is the
    // only document in the corpus whose table carries this shape - a table of
    // exactly one entry - and it is the document that publishes `<valueType/>`,
    // once for each of the ten formats that name the entry. Refusing it took
    // the whole table down with it and dropped all ten lines.
    //
    // More than one descriptor is the composite type. `DataProcessors/
    // РегламентированнаяОтчетностьСоотношенияПоказателей/Templates/Макет` of
    // ERP УХ 3.2.12.6 is the only spreadsheet on the stand that carries one:
    // `{"Pattern",{"S",100,1},{"N",15,2,0}}`, published as
    // `<v8:Type>xs:string</v8:Type><v8:Type>xs:decimal</v8:Type>` -- the two
    // descriptors in their stored order -- followed by `NumberQualifiers` and
    // then `StringQualifiers`. An arity of exactly one was written by hand;
    // reading the declared count instead costs nothing on the 15 058 tables
    // that carry a single descriptor and stops this one from taking its whole
    // table (and with it every `<valueType>` of the document) down.
    let mut items = Vec::with_capacity(fields.len().saturating_sub(1));
    for descriptor in fields.get(1..)? {
        items.push(parse_moxel_value_type_item(
            descriptor,
            generated_types,
            builtin_type_reference,
        )?);
    }
    Some(MoxelValueType { items })
}

fn parse_moxel_value_type_item(
    text: &str,
    generated_types: &BTreeMap<String, String>,
    builtin_type_reference: BuiltinTypeReference,
) -> Option<MoxelValueTypeItem> {
    let payload = split_1c_braced_fields(text, 0)?;
    match unquote_moxel_string(payload.first()?)?.as_str() {
        "B" if payload.len() == 1 => Some(MoxelValueTypeItem::Boolean),
        "S" if payload.len() == 1 => Some(MoxelValueTypeItem::String {
            length: 0,
            allowed_length: "Variable",
        }),
        "S" if payload.len() == 3 => Some(MoxelValueTypeItem::String {
            length: payload.get(1)?.trim().parse().ok()?,
            allowed_length: match payload.get(2)?.trim() {
                "0" => "Fixed",
                "1" => "Variable",
                _ => return None,
            },
        }),
        "N" if payload.len() == 1 => Some(MoxelValueTypeItem::Number {
            digits: 0,
            fraction_digits: 0,
            allowed_sign: "Any",
        }),
        "N" if payload.len() == 4 => Some(MoxelValueTypeItem::Number {
            digits: payload.get(1)?.trim().parse().ok()?,
            fraction_digits: payload.get(2)?.trim().parse().ok()?,
            allowed_sign: match payload.get(3)?.trim() {
                "0" => "Any",
                "1" => "Nonnegative",
                _ => return None,
            },
        }),
        "D" if payload.len() == 1 => Some(MoxelValueTypeItem::Date {
            fractions: "DateTime",
        }),
        // The qualified date descriptor names its own fraction: `"D"` is the
        // date half, `"T"` the time half.
        //
        // Evidence: `Reports/РегламентированноеУведомлениеРегистрацияККТ/
        // Templates/Раздел4_2023` of ERP УХ 3.2.12.6 stores exactly five
        // `Pattern` entries -- `{"S",1,1}`, `{"S",8,1}`, `{"D","D"}`,
        // `{"D","T"}`, `{"S",10,1}` -- and publishes exactly five distinct
        // `<valueType>` blocks, one per entry, among them
        // `<v8:DateFractions>Date</v8:DateFractions>` and
        // `<v8:DateFractions>Time</v8:DateFractions>`. `Раздел1_2023_2` of the
        // same report pairs the same way over its own five entries.
        // Refusing `"T"` emptied the whole table (one unreadable descriptor
        // takes it down by design), so all four documents that carry the
        // fraction lost every `<valueType>` they publish.
        "D" if payload.len() == 2 => match unquote_moxel_string(payload.get(1)?)?.as_str() {
            "D" => Some(MoxelValueTypeItem::Date { fractions: "Date" }),
            "T" => Some(MoxelValueTypeItem::Date { fractions: "Time" }),
            _ => None,
        },
        "#" if payload.len() == 2 => {
            let uuid = parse_uuid_field(payload.get(1)?.trim())?;
            if builtin_type_reference(&uuid) == Some("cfg:CatalogRef") {
                return Some(MoxelValueTypeItem::ConfigTypeSet("CatalogRef"));
            }
            Some(match moxel_config_type_ref(&uuid, generated_types) {
                Some(reference) => MoxelValueTypeItem::ConfigRef(reference),
                None => MoxelValueTypeItem::TypeId(uuid),
            })
        }
        _ => None,
    }
}

/// Names a configuration object type the way `<v8:Type>` publishes it.
///
/// Evidence: `Reports/АнализРаспределенияНДС/Templates/Таблица` carries both
/// forms in one table - `fcd1e4a9-753c-4260-96ee-6b847c186dc5` is the УТ
/// document `РаспределениеНДС` and is published as
/// `d4p1:DocumentRef.РаспределениеНДС`, while
/// `48fa9d68-ae46-4d76-988a-88927f7a0ca6` names no configuration object and is
/// published as `<v8:TypeId>`. Only the object kind that corpus evidences is
/// mapped; any other kind falls back to the identity form rather than guessing
/// its reference suffix.
fn moxel_config_type_ref(uuid: &str, generated_types: &BTreeMap<String, String>) -> Option<String> {
    generated_types.get(&uuid.to_ascii_lowercase()).cloned()
}

/// Decodes the document's input-mask table - a count-prefixed run of localized
/// values sitting directly in front of the fixed root trailer.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 MOXCEL spreadsheet templates):
/// walking back from `len - 6` over localized-value fields always lands on a
/// count that equals the run length, and resolving format member 34 through
/// the run reproduces every published `<mask>` - 1416 references over 683
/// documents, zero mismatches. 618 documents declare the empty table (`0`).
/// Where the root's variable-length tail table ends: right after the last
/// braced root field, i.e. in front of the run of plain scalars the body ends
/// with.
///
/// That run is not a fixed length. It was measured at six on
/// 1С:УТ 11.5.27.75 (`0, 0, 1, 0, 0, 0`) and hardcoded as such; ERP УХ
/// 3.2.12.6 writes five -- e.g. `Document.ЗаявлениеОВвозеТоваров.Template.
/// СтатФормаУчетаПеремещенияТоваров2016Кв1` ends
/// `…,1,{1,2,{"ru","999"},{"en","999"}},0,0,1,0,0`. Subtracting a fixed six
/// there lands one field short of the table, the count check fails, and the
/// whole mask table is dropped: across the ERP УХ templates still differing on
/// the gate, native publishes 2,094 non-empty `<mask>` and 2,190 `<mask/>`
/// against our 606 and 535.
///
/// Anchoring on the last braced field instead reads both shapes and needs no
/// constant. A table whose count is `0` has no braced entry of its own, so the
/// anchor lands in front of some earlier field and the count check below
/// rejects it -- which is the same empty result the fixed offset produced.
fn moxel_root_table_end(fields: &[&str]) -> Option<usize> {
    fields
        .iter()
        .rposition(|field| field.trim_start().starts_with('{'))
        .map(|index| index + 1)
}

pub fn parse_moxel_mask_refs(fields: &[&str]) -> Vec<Vec<MoxelLocalizedValue>> {
    let Some(end) = moxel_root_table_end(fields) else {
        return Vec::new();
    };
    let mut start = end;
    while start > 0 && parse_moxel_localized_values(fields[start - 1]).is_some() {
        start -= 1;
    }
    let Some(count) = start
        .checked_sub(1)
        .and_then(|index| fields.get(index))
        .and_then(|field| field.trim().parse::<usize>().ok())
    else {
        return Vec::new();
    };
    if count != end - start {
        return Vec::new();
    }
    fields[start..end]
        .iter()
        .map(|field| parse_moxel_localized_values(field).unwrap_or_default())
        .collect()
}

/// Decodes the document's control-type table: a count-prefixed run of bare
/// UUID root fields. Evidence (same corpus): 51 documents carry it, and the
/// UUID at the index named by format member 25 equals the published
/// `<controlType>` in all 51 - 285 references, zero mismatches.
pub fn parse_moxel_control_types(fields: &[&str]) -> Vec<String> {
    let shapes = root_shapes(fields);
    for (start, count_field) in fields.iter().enumerate() {
        let count = match shapes
            .as_deref()
            .map(|shapes| shapes.shapes[start].scalar_usize())
        {
            Some(Err(()) | Ok(Some(0))) => continue,
            Some(Ok(Some(count))) => count,
            Some(Ok(None)) | None => {
                let Some(count) = parse_moxel_canonical_positive_count(count_field) else {
                    continue;
                };
                count
            }
        };
        if count > MAX_MOXEL_VALUE_TYPES {
            continue;
        }
        let Some(entries) = fields.get(start + 1..start + 1 + count) else {
            continue;
        };
        // A uuid is a scalar that is no integer.
        if let Some(shapes) = shapes.as_deref()
            && !shapes.shapes[start + 1..start + 1 + count]
                .iter()
                .all(|shape| !shape.braced() && shape.head == OTHER_HEAD)
        {
            continue;
        }
        let Some(uuids) = entries
            .iter()
            .map(|entry| parse_uuid_field(entry.trim()))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        return uuids;
    }
    Vec::new()
}

pub fn parse_moxel_default_format(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> MoxelFormat {
    let shapes = root_shapes(fields);
    fields
        .iter()
        .enumerate()
        // `{1, 0, <border colour>}`.
        .filter(|(index, _)| {
            root_shape_allows(shapes.as_deref(), *index, |shape| {
                shape.len == 3 && shape.leads_with(1)
            })
        })
        .filter_map(|(_, field)| parse_moxel_default_format_field(field, object_refs))
        .next()
        .unwrap_or_default()
}

/// The document's leading default-format record.
///
/// It is the body's fifth top-level field and nothing else: the writer already
/// reads that position when it publishes `<defaultFormatIndex>`. Sweeping the
/// first eight fields for anything that happens to decode as a non-empty format
/// let the sixth field - the column-set block - stand in for a document whose
/// own record is the empty `{0}`, which manufactured a default format, a
/// `<defaultFormatIndex>` the platform does not write, and an empty entry in
/// the pool slot that reference landed on.
pub fn parse_moxel_leading_default_format(
    fields: &[&str],
    style_refs: &[Option<String>],
    number_format_refs: &[Vec<MoxelLocalizedValue>],
) -> Option<MoxelFormat> {
    fields
        .get(MOXEL_LEADING_DEFAULT_FORMAT_FIELD)
        .and_then(|field| parse_moxel_format(field, style_refs, number_format_refs))
        .filter(|format| !format.is_empty())
}

/// Position of the leading default-format record among the top-level fields.
pub const MOXEL_LEADING_DEFAULT_FORMAT_FIELD: usize = 4;

pub fn parse_moxel_default_format_field(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<MoxelFormat> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 3
        || fields.first().map(|field| field.trim()) != Some("1")
        || fields.get(1).map(|field| field.trim()) != Some("0")
    {
        return None;
    }
    let border_color = fields
        .get(2)
        .and_then(|field| parse_moxel_style_ref_slot(field, object_refs))
        .flatten()?;
    Some(MoxelFormat {
        border_color: Some(border_color),
        ..MoxelFormat::default()
    })
}

pub fn parse_moxel_print_settings(fields: &[&str]) -> Option<MoxelPrintSettings> {
    let shapes = root_shapes(fields);
    fields
        .iter()
        .enumerate()
        // `{0, count, (key, value) * count}`, possibly wrapped once in a
        // list whose only member is itself a list.
        .filter(|(index, _)| {
            root_shape_allows(shapes.as_deref(), *index, |shape| {
                (shape.len == 1 && shape.head == OTHER_HEAD)
                    || (shape.braced() && shape.len >= 4 && shape.head == 0)
            })
        })
        .filter_map(|(_, field)| parse_moxel_print_settings_field(field))
        .next()
}

pub fn parse_moxel_print_settings_field(text: &str) -> Option<MoxelPrintSettings> {
    let mut fields = split_1c_braced_fields(text, 0)?;
    if fields.len() == 1 && fields.first()?.trim_start().starts_with('{') {
        fields = split_1c_braced_fields(fields.first()?, 0)?;
    }
    if fields.len() < 4 || fields.first().map(|field| field.trim()) != Some("0") {
        return None;
    }
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    // The declared count is bounded by the record's own length and, below, by
    // the key domain itself: every key has to be in it and no key may repeat,
    // so a record can never name more members than the domain has. The flat 20
    // this used to carry stopped being that bound the moment key 21 joined the
    // domain.
    if count == 0 || fields.len() != count.checked_mul(2)?.checked_add(2)? {
        return None;
    }
    let mut settings = MoxelPrintSettings::default();
    let mut seen_keys = BTreeSet::new();
    for pair in fields[2..].chunks_exact(2) {
        let key = pair.first()?.trim().parse::<usize>().ok()?;
        if !matches!(key, 0..=17 | 19 | 20 | 21) || !seen_keys.insert(key) {
            return None;
        }
        let value = parse_moxel_print_settings_value(pair.get(1)?)?;
        match key {
            // Every member is strict about its own shape, so a token this
            // reader cannot spell refuses the record rather than dropping the
            // member - the strictness the value parser used to get by refusing
            // any `"N"` that was not an integer.
            0 => match value {
                MoxelPrintSettingsValue::Text(name) => settings.page_size = Some(name),
                number => settings.paper = Some(number.as_usize()?),
            },
            1 => settings.page_orientation = value.as_usize().and_then(moxel_page_orientation),
            2 => settings.scale = Some(value.as_usize()?),
            3 => settings.collate = Some(value.as_bool()?),
            4 => settings.copies = Some(value.as_usize()?),
            5 => settings.per_page = Some(value.as_usize()?),
            6 => settings.top_margin = Some(value.as_usize()?),
            7 => settings.left_margin = Some(value.as_usize()?),
            8 => settings.bottom_margin = Some(value.as_usize()?),
            9 => settings.right_margin = Some(value.as_usize()?),
            10 => settings.header_size = Some(value.as_usize()?),
            11 => settings.footer_size = Some(value.as_usize()?),
            12 => settings.fit_to_page = Some(value.as_bool()?),
            13 => settings.black_and_white = Some(value.as_bool()?),
            14 => settings.printer_name = Some(value.into_string()?),
            15 => settings.paper_source = Some(value.as_usize()?),
            16 => settings.page_width = Some(value.into_number_token()?),
            17 => settings.page_height = Some(value.into_number_token()?),
            19 => {
                settings.duplex_type = Some(moxel_duplex_type(value.as_usize()?)?);
            }
            20 => {
                settings.page_placement_alternation =
                    Some(moxel_page_placement_alternation(value.as_usize()?)?);
            }
            21 => settings.first_page_number = Some(value.as_usize()?),
            _ => return None,
        }
    }
    // The record's key set is the published member set, with nothing else
    // deciding either side. Across the 683 stored records in the corpus the
    // two sets are equal in every document and for all eleven distinct key
    // sets that occur - including the two documents that store keys 19 and 20
    // over a *partial* base (1, 2, 5, margins, 14), which a demand for the
    // whole of 0..=17 behind the extended pair refused outright. That demand
    // said "inadmissible" where the evidence only ever said "a shorter key
    // set", so it is gone: the declared count, the key domain and the
    // duplicate check above are the record's whole shape.
    Some(settings)
}

pub enum MoxelPrintSettingsValue {
    Number(String),
    Text(String),
}

impl MoxelPrintSettingsValue {
    pub fn as_usize(&self) -> Option<usize> {
        match self {
            Self::Number(value) => value.parse::<usize>().ok(),
            Self::Text(_) => None,
        }
    }

    /// The stored numeric token, for the members the platform publishes as a
    /// decimal. Admits digits with at most one fractional part, which is the
    /// whole of what the corpus's `"N"` values ever are.
    pub fn into_number_token(self) -> Option<String> {
        let Self::Number(value) = self else {
            return None;
        };
        let (whole, fraction) = value.split_once('.').unwrap_or((value.as_str(), ""));
        (!whole.is_empty()
            && whole.bytes().all(|byte| byte.is_ascii_digit())
            && fraction.bytes().all(|byte| byte.is_ascii_digit()))
        .then_some(value)
    }

    pub fn as_bool(&self) -> Option<bool> {
        self.as_usize().map(|value| value != 0)
    }

    pub fn into_string(self) -> Option<String> {
        match self {
            Self::Number(_) => None,
            Self::Text(value) => Some(value),
        }
    }
}

pub fn parse_moxel_print_settings_value(text: &str) -> Option<MoxelPrintSettingsValue> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 2 {
        return None;
    }
    match fields.first()?.trim().trim_matches('"') {
        "N" => Some(MoxelPrintSettingsValue::Number(
            fields.get(1)?.trim().to_string(),
        )),
        "S" => Some(MoxelPrintSettingsValue::Text(
            unquote_moxel_string(fields.get(1)?.trim()).unwrap_or_else(|| fields[1].to_string()),
        )),
        _ => None,
    }
}

pub fn unquote_moxel_string(value: &str) -> Option<String> {
    let value = value.trim();
    let inner = value.strip_prefix('"')?.strip_suffix('"')?;
    Some(inner.replace("\"\"", "\""))
}

fn remap_moxel_source_fonts(
    source_font_map: &MoxelSourceFontMap,
    spreadsheet: &mut MoxelSpreadsheet,
) {
    let Some(output_fonts) = source_font_map.output_fonts(&spreadsheet.fonts) else {
        return;
    };
    let Some(output_default_font) = source_font_map.output_format_font(&spreadsheet.default_format)
    else {
        return;
    };
    let Some(output_column_fonts) = spreadsheet
        .column_formats
        .iter()
        .map(|format| source_font_map.output_format_font(format))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let Some(output_format_fonts) = spreadsheet
        .formats
        .iter()
        .map(|format| source_font_map.output_format_font(format))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    let Some(output_extra_format_fonts) = spreadsheet
        .extra_formats
        .values()
        .map(|format| source_font_map.output_format_font(format))
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    // The leading default-format record carries a font slot from the same run,
    // so it moves with the rest. Evidence (native 1С:УТ 11.5.27.75):
    // `СписаниеБезналичныхДенежныхСредств/.../ПФ_MXL_ПлатежноеПоручение_ru`
    // stores `{129,0,72}` and publishes its materialized entry as
    // `<font>6</font><width>72</width>`.
    let output_leading_default_font = spreadsheet
        .leading_default_format
        .as_ref()
        .map(|format| source_font_map.output_format_font(format));
    if output_leading_default_font
        .as_ref()
        .is_some_and(Option::is_none)
    {
        return;
    }
    // The width-and-font pair the same record contributes to a materialized
    // default carries a slot from that run too.
    let output_default_format_font = spreadsheet
        .default_format_font
        .map(|source_font_index| source_font_map.output_for_source(source_font_index));
    if output_default_format_font
        .as_ref()
        .is_some_and(Option::is_none)
    {
        return;
    }
    // The source-ordered table carries the same font slots as the split ones,
    // so it has to move with them or a reference resolved through it would name
    // a font the output no longer numbers that way.
    let output_source_format_fonts = spreadsheet
        .source_formats
        .iter()
        .map(|format| source_font_map.output_format_font(format))
        .collect::<Option<Vec<_>>>();

    spreadsheet.fonts = output_fonts;
    spreadsheet.default_format.font = output_default_font;
    if let (Some(format), Some(Some(output_font))) = (
        spreadsheet.leading_default_format.as_mut(),
        output_leading_default_font,
    ) {
        format.font = output_font;
    }
    if let Some(output_font) = output_default_format_font {
        spreadsheet.default_format_font = output_font;
    }
    for (format, output_font) in spreadsheet
        .column_formats
        .iter_mut()
        .zip(output_column_fonts)
    {
        format.font = output_font;
    }
    for (format, output_font) in spreadsheet.formats.iter_mut().zip(output_format_fonts) {
        format.font = output_font;
    }
    for (format, output_font) in spreadsheet
        .extra_formats
        .values_mut()
        .zip(output_extra_format_fonts)
    {
        format.font = output_font;
    }
    match output_source_format_fonts {
        Some(output_source_format_fonts) => {
            for (format, output_font) in spreadsheet
                .source_formats
                .iter_mut()
                .zip(output_source_format_fonts)
            {
                format.font = output_font;
            }
        }
        // A slot this map cannot project would leave the table half-renumbered,
        // which is worse than having no table at all.
        None => spreadsheet.source_formats.clear(),
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_moxel_formats_with_source_map(
    fields: &[&str],
    column_count: usize,
    sparse_source_format_refs: bool,
    source_column_format_refs: &[usize],
    source_column_format_order: &[usize],
    style_refs: &[Option<String>],
    drawing_format_indices: &MoxelFormatRefKinds,
    trailing_drawing_indices: &BTreeSet<usize>,
    number_format_refs: &[Vec<MoxelLocalizedValue>],
) -> (
    Vec<MoxelFormat>,
    Vec<MoxelFormat>,
    Vec<usize>,
    Option<MoxelSourceFormatMap>,
    bool,
) {
    if sparse_source_format_refs
        && !source_column_format_refs.is_empty()
        && !source_column_format_order.is_empty()
        && let Some(formats) = parse_moxel_format_table(
            fields,
            column_count,
            style_refs,
            drawing_format_indices,
            number_format_refs,
        )
    {
        let source_format_map = MoxelSourceFormatMap::try_new(
            formats.len(),
            source_column_format_refs,
            source_column_format_order,
        );
        let sources = (1..=formats.len()).collect::<Vec<_>>();
        let (column_formats, formats) =
            split_moxel_formats_by_source_refs(formats, source_column_format_refs);
        let sources = split_moxel_formats_by_source_refs(sources, source_column_format_refs);
        return (
            column_formats,
            formats,
            moxel_internal_sources(sources),
            source_format_map,
            false,
        );
    }

    let (column_formats, formats, internal_sources, leading_source_column_formats) =
        parse_moxel_formats_with_layout(
            fields,
            column_count,
            sparse_source_format_refs,
            source_column_format_refs,
            style_refs,
            drawing_format_indices,
            trailing_drawing_indices,
            number_format_refs,
        );
    (
        column_formats,
        formats,
        internal_sources,
        None,
        leading_source_column_formats,
    )
}

#[doc(hidden)]
pub fn parse_moxel_formats(
    fields: &[&str],
    column_count: usize,
    sparse_source_format_refs: bool,
    source_column_format_refs: &[usize],
    style_refs: &[Option<String>],
    drawing_format_indices: &MoxelFormatRefKinds,
    number_format_refs: &[Vec<MoxelLocalizedValue>],
) -> (Vec<MoxelFormat>, Vec<MoxelFormat>) {
    let trailing = drawing_format_indices
        .keys()
        .copied()
        .collect::<BTreeSet<_>>();
    let (column_formats, formats, _, _) = parse_moxel_formats_with_layout(
        fields,
        column_count,
        sparse_source_format_refs,
        source_column_format_refs,
        style_refs,
        drawing_format_indices,
        &trailing,
        number_format_refs,
    );
    (column_formats, formats)
}

#[allow(clippy::too_many_arguments)]
fn parse_moxel_formats_with_layout(
    fields: &[&str],
    column_count: usize,
    sparse_source_format_refs: bool,
    source_column_format_refs: &[usize],
    style_refs: &[Option<String>],
    drawing_format_indices: &MoxelFormatRefKinds,
    trailing_drawing_indices: &BTreeSet<usize>,
    number_format_refs: &[Vec<MoxelLocalizedValue>],
) -> (Vec<MoxelFormat>, Vec<MoxelFormat>, Vec<usize>, bool) {
    let all_formats = parse_moxel_format_table(
        fields,
        column_count,
        style_refs,
        drawing_format_indices,
        number_format_refs,
    );
    if let Some(formats) = all_formats {
        let sources = (1..=formats.len()).collect::<Vec<_>>();
        if sparse_source_format_refs && !source_column_format_refs.is_empty() {
            let (column_formats, formats) =
                split_moxel_formats_by_source_refs(formats, source_column_format_refs);
            let sources = split_moxel_formats_by_source_refs(sources, source_column_format_refs);
            return (
                column_formats,
                formats,
                moxel_internal_sources(sources),
                false,
            );
        }
        if prefers_moxel_leading_source_column_formats(&formats, source_column_format_refs) {
            let (column_formats, formats) =
                split_moxel_formats_by_source_refs(formats, source_column_format_refs);
            let sources = split_moxel_formats_by_source_refs(sources, source_column_format_refs);
            return (
                column_formats,
                formats,
                moxel_internal_sources(sources),
                true,
            );
        }
        let (column_formats, formats) = split_moxel_formats_for_output(
            formats,
            column_count,
            sparse_source_format_refs,
            trailing_drawing_indices,
        );
        let sources = split_moxel_formats_for_output(
            sources,
            column_count,
            sparse_source_format_refs,
            trailing_drawing_indices,
        );
        return (
            column_formats,
            formats,
            moxel_internal_sources(sources),
            false,
        );
    }
    if let Some((_, slots)) = parse_moxel_equal_width_only_format_table(fields, column_count) {
        let sources = (1..=slots.len()).collect::<Vec<_>>();
        let formats = slots
            .into_iter()
            .map(|width| MoxelFormat {
                width,
                ..MoxelFormat::default()
            })
            .collect::<Vec<_>>();
        let (column_formats, formats) = split_moxel_formats_for_output(
            formats,
            column_count,
            sparse_source_format_refs,
            trailing_drawing_indices,
        );
        let sources = split_moxel_formats_for_output(
            sources,
            column_count,
            sparse_source_format_refs,
            trailing_drawing_indices,
        );
        return (
            column_formats,
            formats,
            moxel_internal_sources(sources),
            false,
        );
    }
    (Vec::new(), Vec::new(), Vec::new(), false)
}

/// The two halves of a split, concatenated the way the internal table is.
fn moxel_internal_sources((column_sources, sources): (Vec<usize>, Vec<usize>)) -> Vec<usize> {
    column_sources.into_iter().chain(sources).collect()
}

pub fn parse_moxel_format_table(
    fields: &[&str],
    column_count: usize,
    style_refs: &[Option<String>],
    drawing_format_indices: &MoxelFormatRefKinds,
    number_format_refs: &[Vec<MoxelLocalizedValue>],
) -> Option<Vec<MoxelFormat>> {
    // The palette's count and typed descriptors can satisfy the loose legacy
    // format grammar. A confirmed palette is a structural boundary and is
    // excluded while legacy tables before it remain supported.
    let palette_span =
        locate_moxel_style_ref_palette(fields, &BTreeMap::new()).map(|(start, end, _)| start..end);
    let palette_after = palette_span.as_ref().map(|span| span.end);
    let shapes = root_shapes(fields);
    // New packed bodies place the actual table immediately after the palette;
    // try that structurally confirmed position before legacy global fallback.
    for index in palette_after.into_iter().chain(0..fields.len()) {
        if index >= fields.len() {
            continue;
        }
        if palette_span
            .as_ref()
            .is_some_and(|span| span.contains(&index))
        {
            continue;
        }
        // `{count, format * count}`, `column_count < count <= 2048`.
        if root_shape_allows(shapes.as_deref(), index, |shape| {
            shape.may_be_counted(column_count.saturating_add(1), 2048, 1, 1)
        }) && let Some(formats) = parse_moxel_nested_format_table(
            fields[index],
            column_count,
            style_refs,
            drawing_format_indices,
            number_format_refs,
        ) {
            return Some(formats);
        }
        let count = match shapes
            .as_deref()
            .map(|shapes| shapes.shapes[index].scalar_usize())
        {
            Some(Err(())) => continue,
            Some(Ok(Some(count))) => count,
            Some(Ok(None)) | None => {
                let Some(count) = fields
                    .get(index)
                    .and_then(|field| field.trim().parse::<usize>().ok())
                else {
                    continue;
                };
                count
            }
        };
        if count <= column_count || count > 2048 || index + count >= fields.len() {
            continue;
        }
        if let Some(shapes) = shapes.as_deref()
            && !shapes.shapes[index + 1..=index + count]
                .iter()
                .all(|shape| shape.may_be_format())
        {
            continue;
        }
        let mut formats = Vec::with_capacity(count);
        for (format_offset, field) in fields[index + 1..=index + count].iter().enumerate() {
            let Some(mut format) = parse_moxel_format(field, style_refs, number_format_refs) else {
                formats.clear();
                break;
            };
            if let Some(kind) = drawing_format_indices.get(&(format_offset + 1))
                && format.width.is_none()
            {
                let pattern_color = match kind {
                    MoxelFormatRefKind::Drawing => {
                        parse_moxel_drawing_pattern_color(field, style_refs)
                    }
                    MoxelFormatRefKind::Note => None,
                };
                normalize_moxel_drawing_format_with_pattern_color(
                    &mut format,
                    *kind,
                    pattern_color,
                );
            }
            formats.push(format);
        }
        if formats.len() == count {
            return Some(formats);
        }
    }
    None
}

pub fn parse_moxel_equal_width_only_format_table(
    fields: &[&str],
    column_count: usize,
) -> Option<(usize, Vec<Option<usize>>)> {
    if column_count == 0 {
        return None;
    }
    let shapes = root_shapes(fields);
    for index in 0..fields.len() {
        let count = match shapes
            .as_deref()
            .map(|shapes| shapes.shapes[index].scalar_usize())
        {
            Some(Err(())) => continue,
            Some(Ok(Some(count))) => count,
            Some(Ok(None)) | None => {
                let Some(count) = fields
                    .get(index)
                    .and_then(|field| field.trim().parse::<usize>().ok())
                else {
                    continue;
                };
                count
            }
        };
        if count != column_count || index + count >= fields.len() {
            continue;
        }
        let mut saw_width = false;
        let mut slots = Vec::with_capacity(count);
        let mut valid = true;
        for (offset, field) in fields[index + 1..=index + count].iter().enumerate() {
            // `{0}` or `{128, width}`.
            if !root_shape_allows(shapes.as_deref(), index + 1 + offset, |shape| {
                (shape.len == 1 && shape.leads_with(0)) || (shape.len == 2 && shape.leads_with(128))
            }) {
                valid = false;
                break;
            }
            let trimmed = field.trim();
            if trimmed == "{0}" {
                slots.push(None);
                continue;
            }
            let Some(width) = parse_moxel_column_width(trimmed) else {
                valid = false;
                break;
            };
            saw_width = true;
            slots.push(Some(width));
        }
        if valid && saw_width {
            return Some((index, slots));
        }
    }
    None
}

pub fn parse_moxel_nested_format_table(
    text: &str,
    column_count: usize,
    style_refs: &[Option<String>],
    drawing_format_indices: &MoxelFormatRefKinds,
    number_format_refs: &[Vec<MoxelLocalizedValue>],
) -> Option<Vec<MoxelFormat>> {
    let nested = split_1c_braced_fields(text, 0)?;
    let count = nested.first()?.trim().parse::<usize>().ok()?;
    if count <= column_count || count > 2048 || nested.len() != count + 1 {
        return None;
    }
    let mut formats = Vec::with_capacity(count);
    for (format_offset, field) in nested.iter().skip(1).enumerate() {
        let mut format = parse_moxel_format(field, style_refs, number_format_refs)?;
        if let Some(kind) = drawing_format_indices.get(&(format_offset + 1))
            && format.width.is_none()
        {
            let pattern_color = match kind {
                MoxelFormatRefKind::Drawing => parse_moxel_drawing_pattern_color(field, style_refs),
                MoxelFormatRefKind::Note => None,
            };
            normalize_moxel_drawing_format_with_pattern_color(&mut format, *kind, pattern_color);
        }
        formats.push(format);
    }
    Some(formats)
}

fn parse_moxel_drawing_pattern_color(text: &str, style_refs: &[Option<String>]) -> Option<String> {
    let fields = split_1c_braced_fields(text, 0)?;
    let flags = fields.first()?.trim().parse::<u64>().ok()?;
    let values = moxel_format_values(flags, &fields)?;
    parse_moxel_format_style_ref(&values, 13, style_refs)
}

#[doc(hidden)]
pub fn normalize_moxel_drawing_format(format: &mut MoxelFormat) {
    normalize_moxel_drawing_format_with_pattern_color(format, MoxelFormatRefKind::Drawing, None);
}

/// What names a format-table entry that is not a cell, a row or a column: a
/// `<drawing>` record of its own, or only a cell `<note>`.
///
/// Both spend members 1, 3 and 4 of the record on drawing members. They part
/// company on colour: over the `Templates/*/Ext/Template.xml` trees of ERP УХ
/// 3.2.12.6, 1С:УТ 11.5.27.75, БСП demo/base 3.1.12.297 and Документооборот
/// КОРП 3.0.21.3, 363 formats a `<note>` names publish
/// `<backColor>style:ToolTipBackColor</backColor>` and none publishes
/// `style:FormBackColor`, while 73 formats a `<drawing>` names publish
/// `style:FormBackColor` and none publishes `style:ToolTipBackColor`.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum MoxelFormatRefKind {
    Drawing,
    Note,
}

/// Format-table positions a drawing or a note names, by which of the two it is.
pub type MoxelFormatRefKinds = BTreeMap<usize, MoxelFormatRefKind>;

fn normalize_moxel_drawing_format_with_pattern_color(
    format: &mut MoxelFormat,
    kind: MoxelFormatRefKind,
    pattern_color: Option<String>,
) {
    // A drawing-referenced record spends three of the four border slots on
    // drawing members: member 1 is the drawing's own border, member 3 the four
    // packed `drawingHave*Border` flags and member 4 the print flag. Members 2
    // and 5 keep their ordinary meaning; no drawing-referenced record in the
    // corpus publishes a `leftBorder`, `topBorder`, `rightBorder`,
    // `bottomBorder` or `border` at all.
    format.drawing_border = format.left_border.take();
    format.drawing_have_borders = format.right_border.take();
    format.print = format.bottom_border.take().and_then(moxel_print_flag);
    // The colour rewrites below are a drawing's, not a note's: the 380
    // published entries the stand names by a note alone carry no border,
    // print or pattern member at all in 368 of them, `print` in ten,
    // `drawingHaveLeftBorder` plus `print` in one and a `width` in the last
    // (which never reaches here) -- and every one of them keeps
    // `style:ToolTipBackColor` exactly as stored.
    if kind == MoxelFormatRefKind::Note {
        return;
    }
    if pattern_color.is_some() {
        format.text_orientation = None;
        format.pattern_color = pattern_color;
    }
    if format.back_color.is_none() {
        match format.border_color.as_deref() {
            Some("style:ToolTipBackColor") => {
                format.back_color = Some("style:FormBackColor".to_string());
                format.border_color = None;
            }
            Some(
                "style:FormBackColor" | "style:FieldBackColor" | "style:FieldSelectionBackColor",
            ) => {
                format.back_color = format.border_color.take();
            }
            _ => {}
        }
    }
    if format.back_color.as_deref() == Some("style:ToolTipBackColor") {
        format.back_color = Some("style:FormBackColor".to_string());
    }
}

const REPORT_HEADER_TAIL_START: usize = 48;
const REPORT_HEADER_TAIL_LEN: usize = 11;

/// Locates the single-set report-header tail whose back colour the platform
/// writes as a literal instead of the style reference the body carries.
fn moxel_single_set_report_header_tail(
    column_sets: &[MoxelColumnSet],
    column_formats: &[MoxelFormat],
    formats: &[MoxelFormat],
) -> Option<usize> {
    let tail_start = REPORT_HEADER_TAIL_START.checked_sub(column_formats.len() + 1)?;
    let tail = formats.get(tail_start..tail_start + REPORT_HEADER_TAIL_LEN)?;
    (column_sets.len() == 1
        && column_formats.len() == 8
        && tail.iter().all(|format| {
            format.back_color.as_deref() == Some("style:ReportHeaderBackColor")
                && format.border_color.is_none()
                && format.text_placement == Some("Wrap")
        }))
    .then_some(tail_start)
}

fn apply_moxel_report_header_tail_back_color(formats: &mut [MoxelFormat], tail_start: usize) {
    for format in formats
        .iter_mut()
        .skip(tail_start)
        .take(REPORT_HEADER_TAIL_LEN)
    {
        format.back_color = Some("#F4ECC5".to_string());
    }
}

/// The back-colour half alone, for documents whose own line table decoded.
/// Such a document already carries the Solid/2 header line the legacy palette
/// reconstruction had to synthesize, so only the colour compensation is left.
fn normalize_moxel_report_header_tail_back_color(
    column_sets: &[MoxelColumnSet],
    column_formats: &[MoxelFormat],
    lines: &[ResolvedMoxelLine],
    formats: &mut [MoxelFormat],
) {
    let Some(line) = lines.get(1) else {
        return;
    };
    if line.style != "Solid" || line.width != 2 {
        return;
    }
    let Some(tail_start) =
        moxel_single_set_report_header_tail(column_sets, column_formats, formats)
    else {
        return;
    };
    apply_moxel_report_header_tail_back_color(formats, tail_start);
}

pub fn normalize_moxel_single_set_report_header_tail(
    column_sets: &[MoxelColumnSet],
    column_formats: &[MoxelFormat],
    lines: &mut [ResolvedMoxelLine],
    formats: &mut [MoxelFormat],
) {
    let Some(line) = lines.get(1) else {
        return;
    };
    if line.style != "Dotted"
        || line.width != 1
        || !line.transformations.iter().any(|transformation| {
            matches!(transformation, MoxelLineTransformation::DefaultShift { .. })
        })
    {
        return;
    }
    let Some(tail_start) =
        moxel_single_set_report_header_tail(column_sets, column_formats, formats)
    else {
        return;
    };
    if let Some(line) = lines.get_mut(1) {
        line.style = "Solid";
        line.width = 2;
        line.transformations
            .push(MoxelLineTransformation::PostNormalizer {
                reason: "Dotted/1 to Solid/2",
            });
    }
    apply_moxel_report_header_tail_back_color(formats, tail_start);
}

/// Splits a source-ordered table into the entries the column sets name and the
/// rest. It is position-only, so the same call over `1..=n` yields the source
/// position each internal slot came from.
pub fn split_moxel_formats_by_source_refs<T: Clone>(
    formats: Vec<T>,
    source_column_format_refs: &[usize],
) -> (Vec<T>, Vec<T>) {
    let mut selected_refs = BTreeSet::new();
    let mut column_formats = Vec::new();
    for source_format_index in source_column_format_refs {
        if *source_format_index == 0
            || *source_format_index > formats.len()
            || !selected_refs.insert(*source_format_index)
        {
            continue;
        }
        column_formats.push(formats[*source_format_index - 1].clone());
    }
    let formats = formats
        .into_iter()
        .enumerate()
        .filter_map(|(index, format)| {
            let source_format_index = index + 1;
            if selected_refs.contains(&source_format_index) {
                None
            } else {
                Some(format)
            }
        })
        .collect::<Vec<_>>();
    (column_formats, formats)
}

pub fn prefers_moxel_leading_source_column_formats(
    formats: &[MoxelFormat],
    source_column_format_refs: &[usize],
) -> bool {
    if source_column_format_refs.is_empty() || source_column_format_refs.len() >= formats.len() {
        return false;
    }
    if !source_column_format_refs
        .iter()
        .enumerate()
        .all(|(index, source_format_index)| *source_format_index == index + 1)
    {
        return false;
    }
    if !source_column_format_refs.iter().all(|source_format_index| {
        formats
            .get(source_format_index - 1)
            .is_some_and(is_moxel_width_only_format)
    }) {
        return false;
    }
    formats
        .iter()
        .skip(source_column_format_refs.len())
        .any(|format| !is_moxel_width_only_format(format))
}

pub fn is_moxel_width_only_format(format: &MoxelFormat) -> bool {
    format.width.is_some()
        && format.height.is_none()
        && format.font.is_none()
        && format.border.is_none()
        && format.left_border.is_none()
        && format.top_border.is_none()
        && format.right_border.is_none()
        && format.bottom_border.is_none()
        && format.drawing_border.is_none()
        && format.border_color.is_none()
        && format.horizontal_alignment.is_none()
        && format.vertical_alignment.is_none()
        && format.text_color.is_none()
        && format.back_color.is_none()
        && format.pattern_color.is_none()
        && format.pattern.is_none()
        && format.text_placement.is_none()
        && format.text_orientation.is_none()
        && format.fill_type.is_none()
        && !format.number_format_present
        && format.number_format.is_empty()
        && !format.edit_format_present
        && format.edit_format.is_empty()
        && format.hyper_link.is_none()
        && format.protection.is_none()
        && format.hidden.is_none()
        && format.indent.is_none()
        && format.auto_indent.is_none()
        && format.mask_index.is_none()
        && format.pic_index.is_none()
        && format.picture_size_mode.is_none()
        && format.pic_horizontal_alignment.is_none()
        && format.pic_vertical_alignment.is_none()
        && format.text_position.is_none()
        && format.details_use.is_none()
        && format.by_selected_columns.is_none()
        && format.mark_negatives.is_none()
        && format.auto_mark_incomplete.is_none()
        && format.mark_incomplete.is_none()
        && format.column_size_change.is_none()
        && format.left_margin.is_none()
        && format.top_margin.is_none()
        && format.right_margin.is_none()
        && format.bottom_margin.is_none()
}

/// Position-only, like the split above: the same call over `1..=n` yields the
/// source position each internal slot came from.
pub fn split_moxel_formats_for_output<T>(
    mut formats: Vec<T>,
    column_count: usize,
    sparse_source_format_refs: bool,
    trailing_drawing_indices: &BTreeSet<usize>,
) -> (Vec<T>, Vec<T>) {
    if sparse_source_format_refs {
        let trailing_drawing_count = (1..=formats.len())
            .rev()
            .take_while(|format_index| trailing_drawing_indices.contains(format_index))
            .count();
        let column_start = formats
            .len()
            .saturating_sub(trailing_drawing_count + column_count);
        let column_end = formats.len().saturating_sub(trailing_drawing_count);
        let trailing_formats = formats.split_off(column_end);
        let column_formats = formats.split_off(column_start);
        formats.extend(trailing_formats);
        return (column_formats, formats);
    }
    let trailing_drawing_count = (1..=formats.len())
        .rev()
        .take_while(|format_index| trailing_drawing_indices.contains(format_index))
        .count();
    let column_start = formats
        .len()
        .saturating_sub(trailing_drawing_count + column_count);
    let column_end = formats.len().saturating_sub(trailing_drawing_count);
    let trailing_formats = formats.split_off(column_end);
    let column_formats = formats.split_off(column_start);
    formats.extend(trailing_formats);
    (column_formats, formats)
}

pub fn parse_moxel_number_format_refs(
    fields: &[&str],
    column_count: usize,
    style_refs: &[Option<String>],
    _drawing_format_indices: &MoxelFormatRefKinds,
) -> Vec<Vec<MoxelLocalizedValue>> {
    let mut required_count = 0usize;
    let mut start = 0usize;
    let shapes = root_shapes(fields);
    for index in 0..fields.len() {
        if let Some(shapes) = shapes.as_deref() {
            let shape = shapes.shapes[index];
            // A braced field is only ever the nested table
            // `{count, format * count}`; a scalar is only ever its count.
            if shape.braced() {
                if !shape.may_be_counted(column_count.saturating_add(1), 2048, 1, 1) {
                    continue;
                }
            } else {
                match shape.scalar_usize() {
                    Err(()) => continue,
                    Ok(Some(count))
                        if count <= column_count
                            || count > 2048
                            || index + count >= fields.len()
                            || !shapes.shapes[index + 1..=index + count]
                                .iter()
                                .all(|shape| shape.may_be_format()) =>
                    {
                        continue;
                    }
                    _ => {}
                }
            }
        }
        if let Some(nested) = split_1c_braced_fields(fields[index], 0) {
            let Some(count) = nested
                .first()
                .and_then(|field| field.trim().parse::<usize>().ok())
            else {
                continue;
            };
            if count > column_count
                && count <= 2048
                && nested.len() == count + 1
                && nested
                    .iter()
                    .skip(1)
                    .all(|field| parse_moxel_format(field, style_refs, &[]).is_some())
            {
                required_count = nested
                    .iter()
                    .skip(1)
                    .map(|field| parse_moxel_format_localized_value_required_count(field))
                    .max()
                    .unwrap_or(0);
                start = index + 1;
                break;
            }
        }
        let Some(count) = fields
            .get(index)
            .and_then(|field| field.trim().parse::<usize>().ok())
        else {
            continue;
        };
        if count <= column_count || count > 2048 || index + count >= fields.len() {
            continue;
        }
        let format_fields = &fields[index + 1..=index + count];
        if format_fields
            .iter()
            .all(|field| parse_moxel_format(field, style_refs, &[]).is_some())
        {
            required_count = format_fields
                .iter()
                .map(|field| parse_moxel_format_localized_value_required_count(field))
                .max()
                .unwrap_or(0);
            start = index + count + 1;
            break;
        }
    }
    if required_count == 0 {
        return Vec::new();
    }
    for index in start..fields.len() {
        let count = match shapes
            .as_deref()
            .map(|shapes| shapes.shapes[index].scalar_usize())
        {
            Some(Err(())) => continue,
            Some(Ok(Some(count))) => count,
            Some(Ok(None)) | None => {
                let Some(count) = fields
                    .get(index)
                    .and_then(|field| field.trim().parse::<usize>().ok())
                else {
                    continue;
                };
                count
            }
        };
        if count < required_count || count > 1024 || index + count >= fields.len() {
            continue;
        }
        // The first entry is a localized list, `{1, count, ...}`.
        if !root_shape_allows(shapes.as_deref(), index + 1, |shape| shape.leads_with(1)) {
            continue;
        }
        let formats = fields[index + 1..=index + count]
            .iter()
            .map(|field| parse_moxel_localized_values(field))
            .collect::<Option<Vec<_>>>();
        if let Some(formats) = formats {
            return formats;
        }
    }
    Vec::new()
}

pub fn parse_moxel_format_number_format_index(text: &str) -> Option<usize> {
    let fields = split_1c_braced_fields(text, 0)?;
    let flags = fields.first()?.trim().parse::<u64>().ok()?;
    let values = moxel_format_values(flags, &fields)?;
    parse_moxel_format_usize(&values, 24)
}

pub fn parse_moxel_format_edit_format_index(text: &str) -> Option<usize> {
    let fields = split_1c_braced_fields(text, 0)?;
    let flags = fields.first()?.trim().parse::<u64>().ok()?;
    let values = moxel_format_values(flags, &fields)?;
    parse_moxel_format_usize(&values, 32)
}

pub fn parse_moxel_format_localized_value_required_count(text: &str) -> usize {
    [
        parse_moxel_format_number_format_index(text),
        parse_moxel_format_edit_format_index(text),
    ]
    .into_iter()
    .flatten()
    .max()
    .map(|index| index + 1)
    .unwrap_or(0)
}

pub fn parse_moxel_localized_values(text: &str) -> Option<Vec<MoxelLocalizedValue>> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.first()?.trim() != "1" {
        return None;
    }
    let count = fields.get(1)?.trim().parse::<usize>().ok()?;
    if fields.len() != count + 2 {
        return None;
    }
    fields
        .iter()
        .skip(2)
        .map(|field| {
            let pair = split_1c_braced_fields(field, 0)?;
            if pair.len() != 2 {
                return None;
            }
            Some(MoxelLocalizedValue {
                lang: parse_1c_string(pair.first()?)?,
                content: parse_1c_string(pair.get(1)?)?,
            })
        })
        .collect()
}

pub fn parse_moxel_format(
    text: &str,
    style_refs: &[Option<String>],
    number_format_refs: &[Vec<MoxelLocalizedValue>],
) -> Option<MoxelFormat> {
    let fields = split_1c_braced_fields(text, 0)?;
    let flags = fields.first()?.trim().parse::<u64>().ok()?;
    let values = moxel_format_values(flags, &fields)?;
    let left_border = parse_moxel_format_usize(&values, 1);
    let top_border = parse_moxel_format_usize(&values, 2);
    let right_border = parse_moxel_format_usize(&values, 3);
    let bottom_border = parse_moxel_format_usize(&values, 4);
    let border = match (left_border, top_border, right_border, bottom_border) {
        (Some(left), Some(top), Some(right), Some(bottom))
            if left == top && top == right && right == bottom =>
        {
            Some(left)
        }
        _ => None,
    };
    let format = MoxelFormat {
        font: parse_moxel_format_usize(&values, 0),
        border,
        left_border: if border.is_some() { None } else { left_border },
        top_border: if border.is_some() { None } else { top_border },
        right_border: if border.is_some() { None } else { right_border },
        bottom_border: if border.is_some() {
            None
        } else {
            bottom_border
        },
        height: parse_moxel_format_i32(&values, 6),
        border_color: parse_moxel_format_style_ref(&values, 5, style_refs),
        width: parse_moxel_format_usize(&values, 7),
        width_weight_factor: parse_moxel_format_usize(&values, 41),
        horizontal_alignment: parse_moxel_format_usize(&values, 8)
            .and_then(moxel_horizontal_alignment),
        vertical_alignment: parse_moxel_format_usize(&values, 9).and_then(moxel_vertical_alignment),
        back_color: parse_moxel_format_style_ref(&values, 11, style_refs),
        // Member 13 is `patternColor` and member 18 is `textOrientation`; the
        // two were previously read as one slot, with 13 taken as the orientation
        // and 18 admitted only when it stored zero.  Evidence (native 1С:УТ
        // 11.5.27.75, all 683 spreadsheet documents): the platform publishes
        // exactly two orientations, 0 (503 formats) and 900 (10), and the 10
        // nine-hundreds are all that member 18 ever holds beside zero, while the
        // values member 13 holds - 2, 4 and 5 - are never published as an
        // orientation and always accompany a published `patternColor`.
        pattern_color: parse_moxel_format_style_ref(&values, 13, style_refs),
        pattern: parse_moxel_format_usize(&values, 12).and_then(moxel_format_pattern),
        text_color: parse_moxel_format_style_ref(&values, 10, style_refs),
        text_placement: parse_moxel_format_usize(&values, 14).and_then(moxel_text_placement),
        text_orientation: parse_moxel_format_usize(&values, 18),
        fill_type: parse_moxel_format_usize(&values, 15).and_then(moxel_fill_type),
        number_format_present: values[24].is_some(),
        number_format: parse_moxel_format_usize(&values, 24)
            .and_then(|index| number_format_refs.get(index))
            .cloned()
            .unwrap_or_default(),
        edit_format_present: values[32].is_some(),
        edit_format: parse_moxel_format_usize(&values, 32)
            .and_then(|index| number_format_refs.get(index))
            .cloned()
            .unwrap_or_default(),
        contains_value: parse_moxel_format_usize(&values, 22).and_then(moxel_bool_value),
        value_type_index: parse_moxel_format_usize(&values, 23),
        control_type_index: parse_moxel_format_usize(&values, 25),
        drawing_border: None,
        print: None,
        drawing_have_borders: None,
        auto_width_calculation: parse_moxel_format_usize(&values, 40).and_then(moxel_bool_value),
        by_selected_columns: parse_moxel_format_usize(&values, 20)
            .and_then(moxel_by_selected_columns),
        details_use: parse_moxel_format_usize(&values, 19).and_then(moxel_details_use),
        mark_negatives: parse_moxel_format_usize(&values, 21).and_then(moxel_bool_value),
        hyper_link: parse_moxel_format_usize(&values, 26).and_then(moxel_hyper_link),
        auto_mark_incomplete: parse_moxel_format_usize(&values, 28).and_then(moxel_bool_value),
        mark_incomplete: parse_moxel_format_usize(&values, 29).and_then(moxel_false_only),
        protection: parse_moxel_format_usize(&values, 16).and_then(moxel_protection),
        hidden: parse_moxel_format_usize(&values, 17).and_then(moxel_hidden),
        indent: parse_moxel_format_usize(&values, 30),
        auto_indent: parse_moxel_format_usize(&values, 31),
        column_size_change: parse_moxel_format_usize(&values, 33)
            .and_then(moxel_column_size_change),
        mask_index: parse_moxel_format_usize(&values, 34),
        pic_index: parse_moxel_format_usize(&values, 35),
        pic_horizontal_alignment: parse_moxel_format_usize(&values, 36)
            .and_then(moxel_picture_horizontal_alignment),
        pic_vertical_alignment: parse_moxel_format_usize(&values, 37)
            .and_then(moxel_picture_vertical_alignment),
        picture_size_mode: parse_moxel_format_usize(&values, 38).and_then(moxel_picture_size_mode),
        text_position: parse_moxel_format_usize(&values, 39).and_then(moxel_text_position),
        // The mask already decides whether a margin is stored at all, so the
        // stored value is published as it stands. Restricting publication to a
        // stored zero dropped every non-zero one: over the `Template.xml` trees
        // of ERP УХ 3.2.12.6, 1С:УТ 11.5.27.75, БСП demo/base and
        // Документооборот КОРП 3.0.21.3 the platform publishes 62 `leftMargin`
        // 8, 13 `leftMargin`/`rightMargin` 40, 6 `leftMargin` 24, 4
        // `leftMargin` 16, 4 `rightMargin` 8, 3 `bottomMargin` 8 and one
        // `bottomMargin` 28 inside `<format>` across 32 documents.
        left_margin: parse_moxel_format_usize(&values, 42),
        top_margin: parse_moxel_format_usize(&values, 43),
        right_margin: parse_moxel_format_usize(&values, 44),
        bottom_margin: parse_moxel_format_usize(&values, 45),
    };
    // `<pattern>` was synthesized for a record that stores no member 12 when
    // three unrelated members happened to line up. It is a fitted rule: the
    // platform publishes `<pattern>` only where member 12 is stored, and the
    // synthesis invents 15 patterns across 7 documents that the platform never
    // writes - which is the whole difference of those 7 documents.
    Some(format)
}

pub fn moxel_format_values<'a>(flags: u64, fields: &[&'a str]) -> Option<[Option<&'a str>; 64]> {
    let mut values = [None; 64];
    if flags == 0 {
        return (fields.len() == 1).then_some(values);
    }
    let mut field_index = 1usize;
    for (bit, value) in values.iter_mut().enumerate() {
        if flags & (1u64 << bit) == 0 {
            continue;
        }
        let field = *fields.get(field_index)?;
        if moxel_format_bit_is_supported(bit) {
            *value = Some(field);
        }
        field_index += 1;
    }
    (field_index == fields.len()).then_some(values)
}

pub fn moxel_format_bit_is_supported(bit: usize) -> bool {
    matches!(
        bit,
        0 | 1
            | 2
            | 3
            | 4
            | 5
            | 6
            | 7
            | 8
            | 9
            | 10
            | 11
            | 12
            | 13
            | 14
            | 15
            | 16
            | 17
            | 18
            | 19
            | 20
            | 21
            // 22 containsValue, 23 valueType index, 25 controlType index -
            // the three members the platform writes between markNegatives and
            // hyperLink.
            | 22
            | 23
            | 24
            | 25
            | 26
            | 28
            | 29
            | 30
            | 31
            | 32
            | 33
            | 34
            | 35
            | 36
            | 37
            | 38
            | 39
            | 40
            | 41
            | 42
            | 43
            | 44
            | 45
    )
}

pub fn parse_moxel_format_usize(values: &[Option<&str>; 64], bit: usize) -> Option<usize> {
    values
        .get(bit)
        .and_then(|value| value.and_then(|value| value.trim().parse::<usize>().ok()))
}

pub fn parse_moxel_format_i32(values: &[Option<&str>; 64], bit: usize) -> Option<i32> {
    values
        .get(bit)
        .and_then(|value| value.and_then(|value| value.trim().parse::<i32>().ok()))
}

pub fn parse_moxel_format_style_ref(
    values: &[Option<&str>; 64],
    bit: usize,
    style_refs: &[Option<String>],
) -> Option<String> {
    let raw_index = parse_moxel_format_usize(values, bit)?;
    let style_ref_index = remap_moxel_format_style_ref_index(style_refs, raw_index);
    style_refs
        .get(style_ref_index)
        .cloned()
        .flatten()
        .and_then(|style_ref| resolve_moxel_format_style_ref(&style_ref, bit))
        .or_else(|| resolve_moxel_compact_style_ref_index(raw_index, bit))
}

pub fn remap_moxel_format_style_ref_index(
    style_refs: &[Option<String>],
    raw_index: usize,
) -> usize {
    if raw_index == 0 || style_refs.len() < 5 {
        return raw_index;
    }
    let has_gray_embedded_prefix = raw_index == 2
        && style_refs.first().and_then(|slot| slot.as_deref()) == Some("moxel:f527:0:1")
        && style_refs.get(1).and_then(|slot| slot.as_deref()) == Some("moxel:f527:6:1")
        && style_refs.get(2).is_some_and(Option::is_none)
        && style_refs.get(3).and_then(|slot| slot.as_deref()) == Some("style:FormBackColor")
        && style_refs.get(4).and_then(|slot| slot.as_deref()) == Some("style:FormTextColor")
        && style_refs.get(5).and_then(|slot| slot.as_deref()) == Some("d3p1:Gray");
    if has_gray_embedded_prefix {
        return raw_index + 3;
    }
    let has_embedded_prefix = (style_refs[0].as_deref() == Some("moxel:f527:1:1")
        && style_refs[1].as_deref() == Some("moxel:f527:1:2")
        && style_refs[2].as_deref() == Some("moxel:f527:1:3"))
        || (style_refs[0].as_deref() == Some("moxel:f527:1:1")
            && style_refs[1].as_deref() == Some("moxel:f527:0:1"));
    if has_embedded_prefix
        && style_refs[3].as_deref() == Some("style:FormBackColor")
        && style_refs[4].as_deref() == Some("style:FormTextColor")
    {
        return raw_index + 3;
    }
    raw_index
}

pub fn resolve_moxel_format_style_ref(style_ref: &str, bit: usize) -> Option<String> {
    if let Some((family, kind)) = parse_moxel_f527_style_ref(style_ref) {
        return match (bit, family, kind) {
            (11, "0", "1") | (5, "0", "1") => Some("style:ToolTipBackColor".to_string()),
            (10, "0", "1") => Some("style:ToolTipTextColor".to_string()),
            (11, "1", "1") | (5, "1", "1") => Some("style:FormBackColor".to_string()),
            (10, "1", "1") => Some("style:FormTextColor".to_string()),
            (11, "1", "2") | (5, "1", "2") => Some("style:FieldBackColor".to_string()),
            (10, "1", "2") => Some("style:FieldTextColor".to_string()),
            (11, "1", "3") | (10, "1", "3") | (5, "1", "3") => {
                Some("style:FieldSelectionBackColor".to_string())
            }
            _ => None,
        };
    }
    Some(style_ref.to_string())
}

pub fn resolve_moxel_compact_style_ref_index(raw_index: usize, bit: usize) -> Option<String> {
    match (bit, raw_index) {
        (11 | 5, 0) => Some("style:ToolTipBackColor".to_string()),
        (10, 0) => Some("style:ToolTipTextColor".to_string()),
        (11 | 5, 1) => Some("style:FormBackColor".to_string()),
        (10, 1) => Some("style:FormTextColor".to_string()),
        (11 | 5, 2) => Some("style:FieldBackColor".to_string()),
        (10, 2) => Some("style:FieldTextColor".to_string()),
        _ => None,
    }
}

pub fn parse_moxel_f527_style_ref(style_ref: &str) -> Option<(&str, &str)> {
    let suffix = style_ref.strip_prefix("moxel:f527:")?;
    let (family, kind) = suffix.split_once(':')?;
    Some((family, kind))
}

pub fn parse_moxel_style_refs(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> Vec<Option<String>> {
    let Some((_, palette_end, mut style_refs)) =
        locate_moxel_style_ref_palette(fields, object_refs)
    else {
        return Vec::new();
    };

    let is_report_base = moxel_is_report_palette(&style_refs);
    let mut overridden = [false; 4];

    // Overrides are deliberately limited to explicit root containers and are
    // applied only after the bounded base table was located.
    let shapes = root_shapes(fields);
    for (index, field) in fields.iter().enumerate().skip(palette_end) {
        // `{count, (slot, ref) * count}`, `1 <= count <= 2048`.
        if !moxel_palette_override_shape_allows(shapes.as_deref(), index) {
            continue;
        }
        if let Some(overrides) = parse_moxel_indexed_style_ref_overrides(field, object_refs) {
            for (slot_index, style_ref) in overrides {
                if slot_index >= MAX_MOXCEL_STYLE_REFS {
                    return Vec::new();
                }
                if style_refs.len() <= slot_index {
                    style_refs.resize(slot_index + 1, None);
                }
                style_refs[slot_index] = style_ref;
                if let Some(overridden) = overridden.get_mut(slot_index) {
                    *overridden = true;
                }
            }
        }
    }
    // Report placeholders occupy base slots 0, 1 and 3. The marker can be
    // present in the base or supplied by an override. An explicit override
    // in a placeholder position (including ScrollBar) must still win.
    if is_report_base || moxel_is_report_palette(&style_refs) {
        for index in [0, 1, 3] {
            let slot = &mut style_refs[index];
            if !overridden[index] && slot.as_deref() == Some("windows:ScrollBar") {
                *slot = None;
            }
        }
        if !overridden[1] && style_refs[0].is_none() && style_refs[1].is_none() {
            style_refs[1] = Some("style:FormTextColor".to_string());
        }
    }
    style_refs
}

fn moxel_is_report_palette(style_refs: &[Option<String>]) -> bool {
    style_refs.get(2).and_then(|slot| slot.as_deref()) == Some("style:ReportLineColor")
        && style_refs.get(4).and_then(|slot| slot.as_deref()) == Some("auto")
}

fn parse_moxel_raw_palette_provenance(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> MxlPaletteProvenance {
    let raw_slots = locate_moxel_style_ref_palette(fields, object_refs)
        .and_then(|(start, end, _)| fields.get(start + 1..end))
        .map(|slots| slots.iter().map(|slot| (*slot).to_string()).collect())
        .unwrap_or_default();
    MxlPaletteProvenance { raw_slots }
}

const MAX_MOXCEL_STYLE_REFS: usize = 2048;

fn moxel_palette_override_shape_allows(shapes: Option<&RootShapes>, index: usize) -> bool {
    root_shape_allows(shapes, index, |shape| {
        shape.may_be_counted(1, MAX_MOXCEL_STYLE_REFS, 2, 1)
    })
}

fn moxel_palette_overrides_are_supported(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> bool {
    let shapes = root_shapes(fields);
    for (index, field) in fields.iter().enumerate() {
        if !moxel_palette_override_shape_allows(shapes.as_deref(), index) {
            continue;
        }
        if parse_moxel_indexed_style_ref_overrides_with(
            field,
            object_refs,
            parse_moxel_palette_slot_for_location,
        )
        .is_some()
            && parse_moxel_indexed_style_ref_overrides(field, object_refs).is_none()
        {
            return false;
        }
    }
    true
}

fn parse_moxel_canonical_positive_count(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.first() == Some(&b'0') || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    text.parse::<usize>().ok()
}

/// Returns the strict root palette's half-open span and its slots.
fn locate_moxel_style_ref_palette(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> Option<(usize, usize, Vec<Option<String>>)> {
    let (start, end) = locate_moxel_style_ref_palette_span(fields, object_refs).ok()??;
    let refs = fields
        .get(start + 1..end)?
        .iter()
        .map(|entry| parse_moxel_style_ref_slot(entry, object_refs))
        .collect::<Option<Vec<_>>>()?;
    Some((start, end, refs))
}

fn locate_moxel_style_ref_palette_span(
    fields: &[&str],
    object_refs: &BTreeMap<String, String>,
) -> Result<Option<(usize, usize)>, ()> {
    let Some(shapes) = root_shapes(fields) else {
        return locate_moxel_style_ref_palette_in(fields, None, object_refs);
    };
    // Which run is the palette does not depend on the object references -- a
    // slot that names a style item reads with or without them -- so the run
    // is located once per conversion and only its slots are read per call.
    *shapes
        .palette
        .get_or_init(|| locate_moxel_style_ref_palette_in(fields, Some(&*shapes), &BTreeMap::new()))
}

fn locate_moxel_style_ref_palette_in(
    fields: &[&str],
    shapes: Option<&RootShapes>,
    object_refs: &BTreeMap<String, String>,
) -> Result<Option<(usize, usize)>, ()> {
    // A MOXCEL palette is a single, count-prefixed run in the root.  Do not
    // scan arbitrary nested/positional descriptors: those are common in row,
    // drawing and format data and used to corrupt the palette silently.
    let mut candidates = Vec::new();
    for (start, count_field) in fields.iter().enumerate() {
        // A canonical positive count is a scalar of digits with no leading
        // zero, and the run's first slot is `{3, kind, payload}`.
        let count = match shapes.map(|shapes| shapes.shapes[start].scalar_usize()) {
            Some(Err(()) | Ok(Some(0))) => continue,
            Some(Ok(Some(count))) => count,
            Some(Ok(None)) | None => {
                let Some(count) = parse_moxel_canonical_positive_count(count_field) else {
                    continue;
                };
                count
            }
        };
        if count > MAX_MOXCEL_STYLE_REFS {
            continue;
        }
        if !root_shape_allows(shapes, start + 1, |shape| {
            (shape.len == 3 && shape.leads_with(3)) || (shape.len == 4 && shape.leads_with(4))
        }) {
            continue;
        }
        let Some(end) = start
            .checked_add(1)
            .and_then(|value| value.checked_add(count))
        else {
            continue;
        };
        let Some(entries) = fields.get(start + 1..end) else {
            continue;
        };
        if !entries
            .iter()
            .all(|entry| parse_moxel_palette_slot_for_location(entry, object_refs).is_some())
        {
            continue;
        };
        // A count which stops in the middle of a typed run is not canonical.
        if fields
            .get(end)
            .and_then(|entry| parse_moxel_palette_slot_for_location(entry, object_refs))
            .is_some()
        {
            continue;
        }
        if entries
            .iter()
            .any(|entry| parse_moxel_style_ref_slot(entry, object_refs).is_none())
        {
            return Err(());
        }
        candidates.push((start, end));
    }
    // Multiple plausible spans are ambiguous by definition.  Preserve no
    // palette instead of guessing which unrelated root section won.
    if candidates.len() != 1 {
        return Ok(None);
    }
    Ok(candidates.pop())
}

/// Locate a complete typed run even when one of its codes cannot be named.
/// The unresolved slot is rejected before formats can use compact defaults.
fn parse_moxel_palette_slot_for_location(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<Option<String>> {
    parse_moxel_style_ref_slot(text, object_refs).or_else(|| {
        // A structurally complete slot whose code the vocabulary does not name
        // still belongs to the run. Keeping it here lets the strict pass below
        // refuse the whole palette instead of the run silently disappearing --
        // which is what happened when only an unresolved web slot was kept: an
        // unknown Windows ordinal made every colour of the palette vanish.
        moxel_style_ref_slot_is_typed(text).then_some(None)
    })
}

/// Whether the text has the shape of a palette slot, whatever its colour code
/// means. Only the shape is checked: a code outside the tables is exactly the
/// case the strict pass has to refuse, so the code itself is deliberately not
/// parsed here -- an ordinal past `i32` still has to reach that pass.
fn moxel_style_ref_slot_is_typed(text: &str) -> bool {
    // The 8.5 palette slot: `{4,4,{index},5}`.
    if let Some(fields) = split_1c_braced_fields(text, 0)
        && fields.len() == 4
        && fields[0].trim() == "4"
        && fields[1].trim() == "4"
        && fields[3].trim() == "5"
        && let Some(payload) = split_1c_braced_fields(fields[2], 0)
    {
        return payload.len() == 1;
    }
    let Some((kind, payload)) = moxel_style_ref_slot_fields(text) else {
        return false;
    };
    match kind {
        // A single code: RGB, a Windows ordinal, a web ordinal or a style-item
        // code. The code may be unknown; the slot is still a colour slot.
        "0" | "1" | "2" => payload.len() == 1,
        "3" => payload.len() == 1 || (payload.len() == 2 && payload[0].trim() == "0"),
        "4" => payload.len() == 1 && payload[0].trim() == "0",
        _ => false,
    }
}

/// The palette-override container is one count-prefixed table of
/// `(slot, style-ref)` pairs: `{count, slot, ref, slot, ref, ...}`.
///
/// Evidence (native 1С:УТ 11.5.27.75, all 683 MOXCEL spreadsheet templates):
/// 108 documents carry exactly one such container and none carries two. The
/// pair counts observed are 1 (80 documents), 2 (19), 3 (7) and 4 (2), and the
/// first slot named is 0, 2, 3, 4 or 5 - the leading value is the pair count,
/// never a slot index and never a container tag.
///
/// The previous reading took the leading `1` as a tag and hard-coded a second
/// shape `{3,2,...}` whose cursor started at the *second* pair: that shape is
/// simply `count = 3` whose first pair happens to name slot 2, so those six
/// documents silently lost their first override, and the 22 documents whose
/// count is 2, 4, or whose count-3 table starts at slot 3, matched neither
/// branch and lost every override. A container that does not decode as whole
/// pairs of `(index, style-ref slot)` is refused rather than partially read.
pub fn parse_moxel_indexed_style_ref_overrides(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<Vec<(usize, Option<String>)>> {
    parse_moxel_indexed_style_ref_overrides_with(text, object_refs, parse_moxel_style_ref_slot)
}

fn parse_moxel_indexed_style_ref_overrides_with(
    text: &str,
    object_refs: &BTreeMap<String, String>,
    parse_slot: fn(&str, &BTreeMap<String, String>) -> Option<Option<String>>,
) -> Option<Vec<(usize, Option<String>)>> {
    let fields = split_1c_braced_fields(text, 0)?;
    let count = fields.first()?.trim().parse::<usize>().ok()?;
    if count == 0 || count > MAX_MOXCEL_STYLE_REFS || fields.len() != count * 2 + 1 {
        return None;
    }
    let mut overrides = Vec::with_capacity(count);
    for pair in fields.get(1..)?.chunks_exact(2) {
        let slot_index = pair.first()?.trim().parse::<usize>().ok()?;
        let style_ref = parse_slot(pair.get(1)?, object_refs)?;
        overrides.push((slot_index, style_ref));
    }
    Some(overrides)
}

/// Whether the anchored header/footer block is six empty formatted records.
///
/// Read at the block anchor rather than by scanning every six-field window; the
/// two agree on all 683 spreadsheet documents, and only the anchor can be wrong
/// for a reason the document states.
pub fn parse_moxel_empty_headers_footers(fields: &[&str]) -> bool {
    fields
        .get(MOXEL_HEADER_FOOTER_BLOCK_START..MOXEL_HEADER_FOOTER_BLOCK_START + 6)
        .is_some_and(|block| {
            block
                .iter()
                .all(|field| parse_moxel_empty_header_footer(field))
        })
}

pub fn parse_moxel_empty_header_footer(text: &str) -> bool {
    let Some(fields) = split_1c_braced_fields(text, 0) else {
        return false;
    };
    if fields.len() != 5 || fields.first().map(|field| field.trim()) != Some("16") {
        return false;
    }
    if fields.get(1).map(|field| field.trim()) != Some("0")
        || fields.get(3).map(|field| field.trim()) != Some("1")
    {
        return false;
    }
    let Some(text_fields) = fields
        .get(2)
        .and_then(|field| split_1c_braced_fields(field, 0))
    else {
        return false;
    };
    let Some(format_fields) = fields
        .get(4)
        .and_then(|field| split_1c_braced_fields(field, 0))
    else {
        return false;
    };
    text_fields.len() == 2
        && text_fields.first().map(|field| field.trim()) == Some("1")
        && text_fields.get(1).map(|field| field.trim()) == Some("0")
        && format_fields.len() == 3
        && format_fields.first().map(|field| field.trim()) == Some("1")
        && format_fields.get(2).map(|field| field.trim()) == Some("1")
        && format_fields.get(1).and_then(|field| {
            let nested = split_1c_braced_fields(field, 0)?;
            Some(
                nested.len() == 2
                    && nested.first().map(|value| value.trim()) == Some("1")
                    && nested.get(1).map(|value| value.trim()) == Some("0"),
            )
        }) == Some(true)
}

/// Measured palette-namespace colours retain their revision-four record.
pub use ibcmd_1c_vocab::palette::encode_native_record as moxel_palette_color_record;

/// The 2.20 spreadsheet export writes the revision-four Gray background as
/// automatic. The 2.21 export preserves the palette name.
pub fn with_moxel_2_20_color_defaults(xml: String) -> String {
    let binding = moxel_palette_namespace_declaration();
    let qualified = format!("<backColor{binding}>pal:Gray</backColor>");
    const UNQUALIFIED: &str = "<backColor>pal:Gray</backColor>";
    const AUTO: &str = "<backColor>auto</backColor>";
    if !xml.contains(&qualified) && !xml.contains(UNQUALIFIED) {
        return xml;
    }
    let xml = if xml.contains(&qualified) {
        xml.replace(&qualified, AUTO)
    } else {
        xml
    };
    let xml = if xml.contains(UNQUALIFIED) {
        xml.replace(UNQUALIFIED, AUTO)
    } else {
        xml
    };
    if moxel_has_palette_colour(&xml) {
        xml
    } else {
        xml.replacen(&binding, "", 1)
    }
}

fn moxel_has_palette_colour(xml: &str) -> bool {
    xml.match_indices(">pal:").any(|(end, _)| {
        let Some(start) = xml[..end].rfind('<') else {
            return false;
        };
        let Some(tag) = xml[start + 1..end].split_ascii_whitespace().next() else {
            return false;
        };
        matches!(
            tag,
            "borderColor" | "textColor" | "backColor" | "patternColor"
        ) || MOXEL_GROUP_HEADER_COLOR_ROLES
            .iter()
            .any(|&(colour_tag, _)| colour_tag == tag)
    })
}

pub fn parse_moxel_style_ref_slot(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<Option<String>> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() == 4
        && fields[0].trim() == "4"
        && fields[1].trim() == "4"
        && fields[3].trim() == "5"
    {
        let payload = split_1c_braced_fields(fields[2], 0)?;
        if payload.len() != 1 {
            return None;
        }
        // The same table the writer stores with: every `pal:` name resolves,
        // not only `Gray`, or a template this crate wrote could not be read
        // back. An index the table does not carry stays unresolved.
        let index = payload[0].trim().parse::<u8>().ok()?;
        return ibcmd_1c_vocab::palette::by_index(index).map(|name| Some(format!("pal:{name}")));
    }
    let (kind, payload) = moxel_style_ref_slot_fields(text)?;
    match kind {
        "0" if payload.len() == 1 => payload
            .first()
            .filter(|value| value.trim().parse::<u32>().is_ok())
            .and_then(|value| parse_moxel_style_color(value.trim()))
            .map(Some),
        // Kind 1 is a Windows system colour, named by its ordinal. `0` is
        // `ScrollBar` -- the platform's own template writes
        // `d3p1:ScrollBar` for it -- and a code the table does not name leaves
        // the slot unresolved, not empty.
        "1" if payload.len() == 1 => {
            let code: i32 = payload.first()?.trim().parse().ok()?;
            parse_moxel_windows_color(code).map(Some)
        }
        "2" if payload.len() == 1 => payload
            .first()
            .filter(|value| value.trim().parse::<u32>().is_ok())
            .and_then(|value| parse_moxel_web_color(value.trim()))
            .map(Some),
        "3" if payload.len() == 1 => {
            let code: i32 = payload.first()?.trim().parse().ok()?;
            ibcmd_1c_vocab::spellings::style_color(code).map(Some)
        }
        "3" if payload.len() == 2 && payload.first()?.trim() == "0" => {
            let uuid = parse_uuid_field(payload.get(1)?.trim())?;
            Some(moxel_style_ref_for_uuid(&uuid, object_refs))
        }
        "4" if payload.len() == 1 && payload.first()?.trim() == "0" => {
            Some(Some("auto".to_string()))
        }
        _ => None,
    }
}

fn moxel_style_ref_slot_fields(text: &str) -> Option<(&str, BracedFields<'_>)> {
    let fields = split_1c_braced_fields(text, 0)?;
    let [revision, kind, payload] = &*fields else {
        return None;
    };
    if revision.trim() != "3" {
        return None;
    }
    Some((kind.trim(), split_1c_braced_fields(payload, 0)?))
}

#[doc(hidden)]
pub fn parse_moxel_embedded_style_refs(
    text: &str,
    object_refs: &BTreeMap<String, String>,
) -> Vec<Option<String>> {
    let Some(fields) = split_1c_braced_fields(text, 0) else {
        return Vec::new();
    };
    if fields.len() < 3
        || fields.get(1).map(|field| field.trim()) != Some("1")
        || !matches!(fields.first().map(|field| field.trim()), Some("3"))
    {
        return Vec::new();
    }
    let container_kind = fields.first().map(|field| field.trim());
    if fields
        .get(2)
        .and_then(|field| parse_moxel_embedded_style_ref(field, container_kind, object_refs))
        .is_none()
    {
        return Vec::new();
    }
    let mut refs = fields
        .iter()
        .skip(2)
        .filter_map(|field| parse_moxel_embedded_style_ref(field, container_kind, object_refs))
        .collect::<Vec<_>>();
    if moxel_uses_sparse_f527_embedded_slots(&fields, &refs) {
        refs = vec![
            refs[0].clone(),
            None,
            refs[1].clone(),
            None,
            refs[2].clone(),
        ];
    }
    refs
}

#[doc(hidden)]
pub fn moxel_uses_sparse_f527_embedded_slots(fields: &[&str], refs: &[Option<String>]) -> bool {
    let sparse_wrapper = fields.len() == 10
        && fields[3].trim() == "0"
        && fields[4].trim() == "1"
        && fields[6].trim() == "0"
        && fields[7].trim() == "1"
        && fields[9].trim() == "0";
    if !sparse_wrapper || refs.len() != 3 {
        return false;
    }
    matches!(
        (refs[0].as_deref(), refs[1].as_deref(), refs[2].as_deref(),),
        (
            Some("moxel:f527:0:1"),
            Some("moxel:f527:1:3"),
            Some("moxel:f527:1:1"),
        )
    )
}

#[doc(hidden)]
pub fn parse_moxel_embedded_style_ref(
    text: &str,
    container_kind: Option<&str>,
    object_refs: &BTreeMap<String, String>,
) -> Option<Option<String>> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() < 8 || fields.first()?.trim() != "4" || fields.get(1)?.trim() != "0" {
        return None;
    }
    let uuid = parse_uuid_field(fields.get(6)?.trim())?;
    Some(moxel_embedded_style_ref_for_uuid(
        &uuid,
        container_kind,
        fields.get(3).map(|field| field.trim()),
        fields.get(4).map(|field| field.trim()),
        object_refs,
    ))
}

pub fn moxel_style_ref_for_uuid(
    uuid: &str,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    match uuid {
        "f527dc88-1d39-40b3-bcbb-d98b690ead68" => Some("style:FormBackColor".to_string()),
        _ => object_refs
            .get(uuid)
            .and_then(|reference| reference.strip_prefix("StyleItem."))
            .map(|name| format!("style:{name}")),
    }
}

#[doc(hidden)]
pub fn moxel_embedded_style_ref_for_uuid(
    uuid: &str,
    container_kind: Option<&str>,
    family: Option<&str>,
    kind: Option<&str>,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    match (uuid, container_kind, family, kind) {
        ("f527dc88-1d39-40b3-bcbb-d98b690ead68", _, Some(family), Some(kind)) => {
            Some(format!("moxel:f527:{family}:{kind}"))
        }
        _ => moxel_style_ref_for_uuid(uuid, object_refs),
    }
}

/// The platform's web-colour enumeration, indexed by its stored ordinal.
///
/// The ordinals are the enumeration's alphabetical positions. Six of them were
/// missing, and a missing ordinal is not a missing colour: a palette slot the
/// reader refuses makes the whole palette unrecognisable, so the thirteen
/// documents that store one lost every colour they had. Each addition is read
/// off the platform's own output - `Beige` (2 documents), `DarkGray` (4),
/// `DimGray` (1), `MediumBlue` (1), `MediumGray` (5) and `SaddleBrown` (1) are
/// the only published names those documents carry that no other ordinal of
/// theirs accounts for, and each lands in its alphabetical place.
/// A Windows system colour, by ordinal.
///
/// Evidence (native 1С:УТ 11.5.27.75): exactly one palette slot in the whole
/// corpus is a Windows colour - ordinal 16 in
/// `СервисShare/.../ТранспортныйКонтейнер` - and the fourteen formats that name
/// it publish `d3p1:ButtonShadow` in the Windows colour namespace. That was
/// evidence for the ordinal, not a filter: the lookup is the platform's whole
/// enumeration (`ibcmd_1c_vocab::windows_color`), so every ordinal the
/// platform defines resolves except `0`, the palette's unset marker.
/// The Windows system-colour palette slot's own enumeration.
///
/// Measured the same way as `parse_moxel_web_color`: the palette's kind-1
/// slots are paired with the names the platform publishes under the
/// `.../colors/windows` namespace for the same document, counting format-record
/// citations per slot against publications per name.
///
/// | code | name | documents | citations |
/// | ---: | --- | ---: | --- |
/// | 2 | `ActiveTitleBar` | 5 | 4, 8, 4, 4, 2 |
/// | 4 | `MenuBar` | 2 | 1, 1 |
/// | 11 | `InactiveBorder` | 6 | 1 each |
fn parse_moxel_windows_color(code: i32) -> Option<String> {
    // `0` is the platform's `ScrollBar` (its own template writes
    // `d3p1:ScrollBar` for it). An ordinal outside the table stays
    // unresolved.
    let name = ibcmd_1c_vocab::windows_color::by_code(code)?;
    Some(format!("windows:{name}"))
}

/// The ordinal a `d3p1:<Name>` spelling is stored by. Every name in the
/// platform's enumeration answers, so a colour the corpus never spelled is
/// still writable.
pub fn moxel_web_color_code(name: &str) -> Option<u32> {
    ibcmd_1c_vocab::web_color::by_name(name).and_then(|code| u32::try_from(code).ok())
}

pub fn parse_moxel_web_color(value: &str) -> Option<String> {
    let ordinal = i32::try_from(value.parse::<u32>().ok()?).ok()?;
    let name = ibcmd_1c_vocab::web_color::by_code(ordinal)?;
    Some(format!("d3p1:{name}"))
}

pub fn parse_moxel_style_color(value: &str) -> Option<String> {
    parse_moxel_direct_color(value)
}

pub fn parse_moxel_direct_color(value: &str) -> Option<String> {
    let color = value.parse::<u32>().ok()?;
    let red = color & 0xff;
    let green = (color >> 8) & 0xff;
    let blue = (color >> 16) & 0xff;
    Some(format!("#{red:02X}{green:02X}{blue:02X}"))
}

pub fn moxel_horizontal_alignment(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("Left"),
        2 => Some("Right"),
        4 => Some("Justify"),
        5 => Some("Auto"),
        6 => Some("Center"),
        7 => Some("Right"),
        _ => None,
    }
}

pub fn moxel_vertical_alignment(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("Top"),
        4 | 24 => Some("Center"),
        8 | 48 => Some("Bottom"),
        _ => None,
    }
}

pub fn moxel_text_placement(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("Auto"),
        1 => Some("Cut"),
        2 => Some("Block"),
        3 => Some("Wrap"),
        _ => None,
    }
}

pub fn moxel_format_pattern(value: usize) -> Option<&'static str> {
    const PATTERNS: [&str; 19] = [
        "Solid",
        "Pattern1",
        "Pattern2",
        "Pattern3",
        "Pattern4",
        "Pattern5",
        "Pattern6",
        "Pattern7",
        "Pattern8",
        "Pattern9",
        "Pattern10",
        "Pattern11",
        "Pattern12",
        "Pattern13",
        "Pattern14",
        "Pattern15",
        "Pattern16",
        "Pattern17",
        "Pattern18",
    ];
    if value == 255 {
        Some("WithoutPattern")
    } else {
        PATTERNS.get(value).copied()
    }
}

pub fn moxel_false_only(value: usize) -> Option<bool> {
    (value == 0).then_some(false)
}

pub fn moxel_bool_value(value: usize) -> Option<bool> {
    match value {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub fn moxel_column_size_change(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("Normal"),
        1 => Some("QuickChange"),
        _ => None,
    }
}

pub fn moxel_page_orientation(value: usize) -> Option<&'static str> {
    match value {
        1 => Some("Portrait"),
        2 => Some("Landscape"),
        _ => None,
    }
}

pub fn moxel_duplex_type(value: usize) -> Option<&'static str> {
    match value {
        1 => Some("None"),
        // Evidence: `Reports/КонтрольПлатежаНаСоответствие275ФЗ/Templates/
        // СоставКонтролей` of ERP УХ 3.2.12.6 stores `2` at key 19 and the
        // platform publishes `<duplexType>FlipPagesLeft</duplexType>`. The
        // code was outside this table, and an unspellable member refuses the
        // whole record, so the document lost its entire `<printSettings>`.
        2 => Some("FlipPagesLeft"),
        4 => Some("UsePrinterSettings"),
        _ => None,
    }
}

pub fn moxel_page_placement_alternation(value: usize) -> Option<&'static str> {
    (value == 0).then_some("Auto")
}

pub fn moxel_fill_type(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("Text"),
        1 => Some("Parameter"),
        2 => Some("Template"),
        _ => None,
    }
}

pub fn moxel_details_use(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("Cell"),
        1 => Some("Row"),
        2 => Some("WithoutProcessing"),
        _ => None,
    }
}

pub fn moxel_by_selected_columns(value: usize) -> Option<bool> {
    match value {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// `<print>` is stored inverted, the spelling `protection` (member 16) carries:
/// the corpus holds only the value 1, published as `false`.
pub fn moxel_print_flag(value: usize) -> Option<bool> {
    match value {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

pub fn moxel_protection(value: usize) -> Option<bool> {
    match value {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

pub fn moxel_hidden(value: usize) -> Option<bool> {
    match value {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

pub fn moxel_hyper_link(value: usize) -> Option<bool> {
    match value {
        1 => Some(true),
        0 => Some(false),
        _ => None,
    }
}

pub fn moxel_picture_size_mode(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("RealSize"),
        1 => Some("Stretch"),
        2 => Some("Proportionally"),
        4 => Some("AutoSize"),
        7 => Some("ByFontSize"),
        _ => None,
    }
}

pub fn moxel_picture_horizontal_alignment(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("Left"),
        2 => Some("Right"),
        5 => Some("Auto"),
        6 => Some("Center"),
        _ => None,
    }
}

pub fn moxel_picture_vertical_alignment(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("Top"),
        8 => Some("Bottom"),
        24 => Some("Center"),
        _ => None,
    }
}

/// Member 39 of the format record.
///
/// Measured on ERP УХ 3.2.12.6 by pairing each document's stored member-39
/// values with the `<textPosition>` values the platform publishes for the
/// same document. Every one of the 16 `Template.xml` that publish a
/// non-`Auto` position was decoded out of `cf extract`'s `unpacked.bin`, and
/// in each the two multisets agree exactly, with no unpaired stored value and
/// no unpaired published one:
///
/// | code | published | documents | occurrences |
/// | ---: | --- | ---: | ---: |
/// | 0 | `Left` | 1 | 1 |
/// | 1 | `Right` | 5 | 13 |
/// | 2 | `Top` | 1 | 2 |
/// | 3 | `Bottom` | 2 | 2 |
/// | 4 | `OnTop` | 7 | 7 |
/// | 5 | `Auto` | 1 | 1 |
///
/// `ОбменСКонтрагентами/ШтампПЭП_ru` is the one document that mixes two
/// codes (`5` and `1`) and publishes exactly one `Auto` and one `Right`, so
/// the pairing is not an artefact of one code per document. `Auto` is
/// otherwise published 513 times across the corpus, in documents this writer
/// already reproduces byte for byte.
///
/// Codes 2, 3 and 4 were absent from this table, and the format member was
/// dropped whole wherever they occurred, taking 7 ERP УХ documents' whole
/// `<format>` element with it. A code the corpus does not spell stays a typed
/// refusal.
pub fn moxel_text_position(value: usize) -> Option<&'static str> {
    match value {
        0 => Some("Left"),
        1 => Some("Right"),
        2 => Some("Top"),
        3 => Some("Bottom"),
        4 => Some("OnTop"),
        5 => Some("Auto"),
        _ => None,
    }
}

pub fn parse_moxel_column_width(text: &str) -> Option<usize> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 2 || fields.first()?.trim() != "128" {
        return None;
    }
    fields.get(1)?.trim().parse::<usize>().ok()
}

pub fn parse_moxel_line(text: &str) -> Option<MoxelLine> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() != 3 || fields.first()?.trim() != "3" || fields.get(1)?.trim() != "3" {
        return None;
    }
    let payload = split_1c_braced_fields(fields.get(2)?, 0)?;
    let style = match payload.first()?.trim() {
        "-1" => "None",
        "-3" => "Solid",
        "-10" => "Dotted",
        "-11" => "Dotted",
        _ => return None,
    };
    Some(MoxelLine {
        gap: false,
        style,
        line_type: "v8ui:SpreadsheetDocumentCellLineType",
        width: 1,
    })
}

/// A document's page breaks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MoxelPageBreaks {
    pub vertical: Vec<i64>,
    pub horizontal: Vec<i64>,
}

/// The page breaks, read off the root behind the grouping block.
///
/// Shape, from platform probes (`_onecdec/make_template_probe.py`, fixture
/// `page_breaks`): the grouping block `{rowGroups…, columnGroups…, 0, 0}` is
/// followed by the vertical breaks `count, position * count`, the horizontal
/// breaks `count, (position, -1) * count`, and then the braced merge list. A
/// document with breaks at rows 2 and 3 and at column 1 stores
/// `…,0,0,2,2,3,1,1,-1,{<merges>}` where one without stores `…,0,0,0,0,{…}`;
/// the platform writes every `<verticalPageBreak>` before any
/// `<horizontalPageBreak>`, both behind the groups and ahead of `<merge>`.
/// Two real configurations write 11 documents each with one vertical break.
///
/// The block is found from the back: the last root position at which empty
/// or parsed group runs, the two zeros and both break lists end exactly at a
/// braced member.
pub fn parse_moxel_page_breaks(fields: &[&str]) -> MoxelPageBreaks {
    let token = |index: usize| fields.get(index).map(|field| field.trim());
    let count_at = |index: usize| token(index).and_then(|value| value.parse::<usize>().ok());
    // A break position may be negative: one 8.3.27 corpus writes
    // `<position>-126</position>` for a stored `-126`.
    let position_at = |index: usize| token(index).and_then(|value| value.parse::<i64>().ok());
    let parse_at = |start: usize| -> Option<MoxelPageBreaks> {
        let (_, cursor) = parse_moxel_group_run(fields, start)?;
        let (_, cursor) = parse_moxel_group_run(fields, cursor)?;
        if token(cursor)? != "0" || token(cursor + 1)? != "0" {
            return None;
        }
        let mut cursor = cursor + 2;
        let vertical_count = count_at(cursor)?;
        let mut vertical = Vec::with_capacity(vertical_count.min(4096));
        for index in 0..vertical_count {
            vertical.push(position_at(cursor + 1 + index)?);
        }
        cursor += 1 + vertical_count;
        let horizontal_count = count_at(cursor)?;
        let mut horizontal = Vec::with_capacity(horizontal_count.min(4096));
        for index in 0..horizontal_count {
            horizontal.push(position_at(cursor + 1 + index * 2)?);
            if token(cursor + 2 + index * 2)? != "-1" {
                return None;
            }
        }
        cursor += 1 + horizontal_count * 2;
        token(cursor)?.starts_with('{').then_some(MoxelPageBreaks {
            vertical,
            horizontal,
        })
    };
    (0..fields.len())
        .rev()
        .find_map(parse_at)
        .unwrap_or_default()
}

pub fn parse_moxel_merge_regions(
    fields: &[&str],
) -> (Vec<MoxelMerge>, Vec<MoxelMerge>, Vec<MoxelMerge>) {
    let mut merges = Vec::new();
    let mut horizontal_unmerges = Vec::new();
    let mut vertical_unmerges = Vec::new();
    let shapes = root_shapes(fields);
    for (field_merges, field_horizontal_unmerges, field_vertical_unmerges) in fields
        .iter()
        .enumerate()
        // `{count, region * count}`, `1 <= count <= 4096`.
        .filter(|(index, _)| {
            root_shape_allows(shapes.as_deref(), *index, |shape| {
                shape.may_be_counted(1, 4096, 1, 1)
            })
        })
        .filter_map(|(_, field)| parse_moxel_merge_region_list(field))
    {
        merges.extend(field_merges);
        horizontal_unmerges.extend(field_horizontal_unmerges);
        vertical_unmerges.extend(field_vertical_unmerges);
    }
    normalize_moxel_merge_order(&mut merges);
    (merges, horizontal_unmerges, vertical_unmerges)
}

pub fn normalize_moxel_merge_order(merges: &mut Vec<MoxelMerge>) {
    if merges.len() < 2 {
        return;
    }
    let mut ordered = Vec::with_capacity(merges.len());
    let mut finite = merges
        .iter()
        .filter(|merge| merge.row >= 0 && merge.column >= 0)
        .cloned()
        .collect::<Vec<_>>();
    // Native XML orders finite regions by row and column and deduplicates
    // identical finite entries (corpus-stored-merge-rules). Unbounded-axis
    // phases (`r < 0` or `c < 0`) keep their existing order and multiplicity
    // (measured on 8.3.27.2214: repeated `<r>-1</r>` and `<c>-1</c>` merges
    // are preserved verbatim).
    finite.sort_by_key(|merge| (merge.row, merge.column));
    let mut seen_finite = BTreeSet::new();
    finite.retain(|merge| {
        seen_finite.insert((
            merge.row,
            merge.column,
            merge.height,
            merge.width,
            merge.columns_id.clone(),
        ))
    });
    ordered.extend(finite);
    ordered.extend(
        merges
            .iter()
            .filter(|merge| merge.row < 0 && merge.column >= 0)
            .cloned(),
    );
    ordered.extend(
        merges
            .iter()
            .filter(|merge| merge.row >= 0 && merge.column < 0)
            .cloned(),
    );
    ordered.extend(
        merges
            .iter()
            .filter(|merge| merge.row < 0 && merge.column < 0)
            .cloned(),
    );
    *merges = ordered;
}

pub fn parse_moxel_merge_region_list(
    text: &str,
) -> Option<(Vec<MoxelMerge>, Vec<MoxelMerge>, Vec<MoxelMerge>)> {
    let fields = split_1c_braced_fields(text, 0)?;
    let count = fields.first()?.trim().parse::<usize>().ok()?;
    if count == 0 || count > 4096 || fields.len() != count + 1 {
        return None;
    }
    let mut merges = Vec::with_capacity(count);
    let mut horizontal_unmerges = Vec::new();
    let mut vertical_unmerges = Vec::new();
    for field in fields.iter().skip(1) {
        let (merge, kind) = parse_moxel_merge_region(field)?;
        match kind {
            0 => merges.push(merge),
            1 => horizontal_unmerges.push(merge),
            2 => vertical_unmerges.push(merge),
            _ => return None,
        }
    }
    Some((merges, horizontal_unmerges, vertical_unmerges))
}

pub fn parse_moxel_merge_region(text: &str) -> Option<(MoxelMerge, usize)> {
    let fields = split_1c_braced_fields(text, 0)?;
    if fields.len() < 4 {
        return None;
    }
    let begin_column = fields.first()?.trim().parse::<i32>().ok()?;
    let begin_row = fields.get(1)?.trim().parse::<i32>().ok()?;
    let end_column = fields.get(2)?.trim().parse::<i32>().ok()?;
    let end_row = fields.get(3)?.trim().parse::<i32>().ok()?;
    if end_row < begin_row || end_column < begin_column {
        return None;
    }
    let kind = fields
        .get(4)
        .and_then(|field| field.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let columns_id = fields
        .get(5)
        .and_then(|field| parse_non_zero_uuid(field.trim()));
    Some((
        MoxelMerge {
            row: begin_row,
            column: begin_column,
            height: end_row - begin_row,
            width: end_column - begin_column,
            columns_id,
        },
        kind,
    ))
}

#[allow(dead_code)]
pub fn parse_moxel_area_list(text: &str) -> Option<Vec<MoxelArea>> {
    let items = parse_moxel_named_item_list(text)?;
    let areas = items
        .into_iter()
        .filter_map(|item| match item {
            MoxelNamedItem::Cells(area) => Some(area),
            MoxelNamedItem::Drawing { .. } => None,
        })
        .collect::<Vec<_>>();
    (!areas.is_empty()).then_some(areas)
}

pub fn parse_moxel_named_item_list(text: &str) -> Option<Vec<MoxelNamedItem>> {
    let fields = split_1c_braced_fields(text, 0)?;
    let count = fields.first()?.trim().parse::<usize>().ok()?;
    // Evidence (native ERP УХ 3.2.12.6): the arity check right below
    // (`fields.len() == count * 2 + 1`) is already a complete, self-validating
    // structural guard -- the declared `count` must exactly match the actual
    // field layout the text carries, which a coincidental false match cannot
    // satisfy for anything but a trivially small count. A `count > 512` cap
    // formerly rejected the whole list outright on any larger table; real
    // regulated-report templates publish named cell ranges by the hundreds
    // (e.g. `Documents/ЗаявлениеВФССОВозмещенииВыплатРодителямДетейИнвалидов/
    // Templates/ЗаявлениеВФССДополнительныеДниОтпуска_2017` declares 700), so
    // the cap dropped every `<namedItem>` in the document, not merely the
    // members past the 512th -- the same "fixed arity/whitelist instead of
    // the declared count" defect class this project has hit before.
    if count == 0 || fields.len() != count * 2 + 1 {
        return None;
    }
    let mut items = Vec::with_capacity(count);
    for index in 0..count {
        let name = parse_1c_string(fields.get(index * 2 + 1)?)?;
        if let Some(item) = parse_moxel_named_item(fields.get(index * 2 + 2)?, name) {
            items.push(item);
        }
    }
    (!items.is_empty()).then_some(items)
}

pub fn parse_moxel_named_item(text: &str, name: String) -> Option<MoxelNamedItem> {
    let fields = split_1c_braced_fields(text, 0)?;
    match fields.first()?.trim() {
        "1" => {
            let bounds = split_1c_braced_fields(fields.get(1)?, 0)?;
            parse_moxel_bounds_area(&bounds, name).map(MoxelNamedItem::Cells)
        }
        "2" => Some(MoxelNamedItem::Drawing {
            name,
            drawing_id: fields.get(1)?.trim().parse::<usize>().ok()?,
        }),
        _ => None,
    }
}

#[allow(dead_code)]
pub fn parse_moxel_area(text: &str, name: String) -> Option<MoxelArea> {
    match parse_moxel_named_item(text, name)? {
        MoxelNamedItem::Cells(area) => Some(area),
        MoxelNamedItem::Drawing { .. } => None,
    }
}

pub fn parse_moxel_bounds_area(bounds: &[&str], name: String) -> Option<MoxelArea> {
    let area_type = match bounds.first()?.trim() {
        "1" => "Rows",
        "2" => "Columns",
        "3" => "Rectangle",
        _ => return None,
    };
    Some(MoxelArea {
        name,
        area_type,
        begin_column: bounds.get(1)?.trim().parse::<i32>().ok()?,
        begin_row: bounds.get(2)?.trim().parse::<i32>().ok()?,
        end_column: bounds.get(3)?.trim().parse::<i32>().ok()?,
        end_row: bounds.get(4)?.trim().parse::<i32>().ok()?,
        columns_id: bounds
            .get(5)
            .and_then(|value| parse_non_zero_uuid(value.trim())),
    })
}

/// Render a complete document, refusing unmeasured cell values even when the
/// caller constructed the spreadsheet without decoder admission.
pub fn format_moxel_spreadsheet_xml(
    spreadsheet: &MoxelSpreadsheet,
) -> Result<String, MxlDiagnostic> {
    // Public callers may construct a spreadsheet without decoder admission.
    for row in &spreadsheet.rows {
        validate_moxel_row_values(row)?;
    }
    let output_format_indices = moxel_output_format_indices(spreadsheet);
    let output_format_index_map = moxel_output_format_index_map(&output_format_indices);
    render_moxel_spreadsheet_xml(
        spreadsheet,
        &output_format_indices,
        &output_format_index_map,
        MoxelChartSeriesAutomaticName::Stored,
    )
}

/// The `<font>` table a spreadsheet document actually publishes.
///
/// Evidence (native 1С:УТ 11.5.27.75 dump, all 1335 `Templates/*/Ext/
/// Template.xml`): every published `<font>` table is exactly the set of fonts
/// the written `<format>` table references, listed in first-reference order.
/// 555 documents carry font references; every one of them is
/// first-reference-exact, none has an unreferenced entry, and there is no
/// counterexample. The MOXCEL font run itself is stored in an unrelated order.
///
/// The projection is derived from the very sequence of `<format>` elements the
/// writer is about to emit, which makes it an identity on any document that
/// already satisfies the invariant.
struct MoxelFontProjection {
    /// Published font slots, in order, as indices into the decoded run.
    fonts: Vec<usize>,
    /// Decoded font slot -> published slot, or `None` when unreferenced.
    font_slots: Vec<Option<usize>>,
}

impl MoxelFontProjection {
    fn font(&self, decoded_slot: Option<usize>) -> Option<usize> {
        decoded_slot.and_then(|slot| self.font_slots.get(slot).copied().flatten())
    }
}

fn moxel_font_projection(
    spreadsheet: &MoxelSpreadsheet,
    output_format_indices: &[usize],
) -> Result<Option<MoxelFontProjection>, MxlDiagnostic> {
    // Without a recognized run there is no slot bound or basis for
    // renumbering. Keep the format references verbatim. A decoded run
    // that was subsequently cleared still has to pass the checks below.
    if spreadsheet.fonts.is_empty() && spreadsheet.unresolved_font_styles.is_none() {
        return Ok(None);
    }
    let mut keep_source_slots = false;
    let mut fonts = Vec::new();
    let mut font_slots = vec![None; spreadsheet.fonts.len()];
    let formats = output_format_indices
        .iter()
        .map(|index| moxel_format_for_index(spreadsheet, *index));
    // A leading default can materialize as an additional published format.
    for format in formats.chain(spreadsheet.leading_default_format.iter().cloned()) {
        // An empty format is written as `<format/>` and references nothing.
        if format.is_empty() {
            continue;
        }
        let Some(decoded_slot) = format.font else {
            continue;
        };
        let Some(slot) = font_slots.get_mut(decoded_slot) else {
            // An omitted style can leave a valid source slot beyond the
            // decoded run. Preserve the original unprojected output in that
            // case, but still check every other reference for damage.
            if decoded_slot - spreadsheet.fonts.len()
                < spreadsheet.unresolved_font_styles.unwrap_or_default()
            {
                keep_source_slots = true;
                continue;
            }
            return Err(MxlDiagnostic::writer(
                "mxl.writer.font",
                format!("MOXCEL format references missing font slot {decoded_slot}"),
            ));
        };
        if slot.is_none() {
            *slot = Some(fonts.len());
            fonts.push(decoded_slot);
        }
    }
    Ok((!keep_source_slots).then_some(MoxelFontProjection { fonts, font_slots }))
}

fn format_moxel_spreadsheet_xml_with_plan(
    spreadsheet: &MoxelSpreadsheet,
    plan: &MxlSpreadsheetWritePlan,
    policy: MoxelChartSeriesAutomaticName,
) -> Result<String, MxlDiagnostic> {
    // Palette slots and source-slot maps are retained for diagnostics and later
    // writer migration.  This renderer only receives their already-resolved
    // output projection and does not inspect raw MOXCEL values.
    let _ = (&plan.palette, &plan.format_map);
    render_moxel_spreadsheet_xml(
        spreadsheet,
        &plan.output_format_indices,
        &plan.output_format_index_map,
        policy,
    )
}

/// The four packed drawing-border flags, in publication order. Their weights
/// are 1, 2, 4 and 8: mask 2 is the only corpus value that separates a single
/// member and it publishes `top` alone, so `top` weighs 2 and the other three
/// follow the order the platform writes them in. The corpus holds no other
/// mask than 0, 2 and 15, which cannot separate left from right from bottom.
const MOXEL_DRAWING_HAVE_BORDER_TAGS: [&str; 4] = [
    "drawingHaveLeftBorder",
    "drawingHaveTopBorder",
    "drawingHaveRightBorder",
    "drawingHaveBottomBorder",
];

/// The published form of a format that carries no members.
const EMPTY_MOXEL_FORMAT_XML: &str = "\t<format/>\r\n";

/// The pool position the platform names for a format body.
///
/// Evidence (native 1С:УТ 11.5.27.75, every `Templates/*/Ext/Template.xml` that
/// decodes as a spreadsheet): 618 of the 683 documents publish
/// `<defaultFormatIndex>`, and in 614 of them the value is the position of the
/// *first* `<format>` element of the document whose published bytes equal the
/// bytes at the published position. The platform therefore names format
/// content, not a slot: a duplicate entry later in the pool is never named.
/// Four documents name a later duplicate and are left to the ordinary path.
fn first_equal_published_format(published_formats: &[String], position: usize) -> usize {
    let Some(body) = position
        .checked_sub(1)
        .and_then(|at| published_formats.get(at))
    else {
        return position;
    };
    published_formats
        .iter()
        .position(|candidate| candidate == body)
        .map(|at| at + 1)
        .unwrap_or(position)
}

fn render_moxel_spreadsheet_xml(
    spreadsheet: &MoxelSpreadsheet,
    output_format_indices: &[usize],
    output_format_index_map: &BTreeMap<usize, usize>,
    policy: MoxelChartSeriesAutomaticName,
) -> Result<String, MxlDiagnostic> {
    let mut xml = String::from(
        "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<document xmlns=\"http://v8.1c.ru/8.2/data/spreadsheet\" xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\" xmlns:v8=\"http://v8.1c.ru/8.1/data/core\" xmlns:v8ui=\"http://v8.1c.ru/8.1/data/ui\" xmlns:xs=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\r\n",
    );
    let children = render_moxel_spreadsheet_children_xml(
        spreadsheet,
        output_format_indices,
        output_format_index_map,
        policy,
    )?;
    xml.push_str(&children);
    xml.push_str("</document>");
    Ok(moxel_bind_palette_at_document_root(xml))
}

fn render_moxel_spreadsheet_children_xml(
    spreadsheet: &MoxelSpreadsheet,
    output_format_indices: &[usize],
    output_format_index_map: &BTreeMap<usize, usize>,
    policy: MoxelChartSeriesAutomaticName,
) -> Result<String, MxlDiagnostic> {
    for row in &spreadsheet.rows {
        validate_moxel_row_values(row)?;
    }
    let emit_first_row_format_index =
        moxel_column_format_slots(&spreadsheet.column_sets, spreadsheet.column_count) == 0;
    let font_projection = moxel_font_projection(spreadsheet, output_format_indices)?;
    // The published format pool, rendered up front so that a reference into it
    // can be normalised against the bytes it names rather than against the
    // internal slot it came from.
    let published_formats = output_format_indices
        .iter()
        .map(|format_index| {
            let mut body = String::new();
            push_moxel_format_xml_with_fonts(
                &mut body,
                spreadsheet,
                *format_index,
                font_projection.as_ref(),
            );
            body
        })
        .collect::<Vec<_>>();
    // A stored reference names a position in the body's own format table, and
    // the platform answers it with the pool position that carries that entry's
    // published bytes - the same convention `<defaultFormatIndex>` follows.
    //
    // Evidence (native 1С:УТ 11.5.27.75, every `Templates/*/Ext/Template.xml`
    // that decodes as a spreadsheet): 96 header/footer references over 87
    // documents and 76 column-set references over 1810 column sets, and all
    // 172 name the *first* pool position holding their bytes - none names a
    // later duplicate and none points past the pool.
    // Where the pool is the platform's own first-reference walk, a stored
    // reference is answered by the position of the entry it actually names -
    // the walk already put every entry where the platform puts it, and a
    // duplicate body later in the table keeps its own position.
    let source_first_use_position = |source_format_ref: usize| -> Option<usize> {
        let ordered = spreadsheet
            .first_use_pool
            .as_ref()
            .filter(|ordered| ordered.as_slice() == output_format_indices)?;
        let internal = spreadsheet
            .internal_sources
            .iter()
            .position(|source| *source == source_format_ref)
            .map(|at| at + 1)?;
        ordered
            .iter()
            .position(|slot| *slot == internal)
            .map(|at| at + 1)
    };
    let published_source_format = |source_format_ref: usize| -> Option<usize> {
        if let Some(position) = source_first_use_position(source_format_ref) {
            return Some(position);
        }
        let format = source_format_ref
            .checked_sub(1)
            .and_then(|at| spreadsheet.source_formats.get(at))?;
        let mut body = String::new();
        push_moxel_format_body_xml(&mut body, spreadsheet, format, font_projection.as_ref());
        published_formats
            .iter()
            .position(|entry| *entry == body)
            .map(|at| at + 1)
    };
    let mut xml = String::new();
    push_moxel_language_settings_xml(&mut xml, spreadsheet.language_settings.as_ref());
    for column_set in &spreadsheet.column_sets {
        push_moxel_columns_xml(
            &mut xml,
            column_set,
            output_format_index_map,
            &published_source_format,
        );
    }
    for row in &spreadsheet.rows {
        push_moxel_row_xml(
            &mut xml,
            row,
            output_format_index_map,
            emit_first_row_format_index,
        )?;
    }
    for drawing in &spreadsheet.drawings {
        push_moxel_drawing_xml_with_policy(&mut xml, drawing, output_format_index_map, policy);
    }
    if let Some(slots) = &spreadsheet.header_footer_slots {
        // A zero reference publishes `<f>0</f>` as stored. A non-zero one names
        // a position in the body's own format table, and the platform answers
        // with the pool position that carries that entry's bytes.
        //
        // Evidence (native 1С:УТ 11.5.27.75, every `Templates/*/Ext/
        // Template.xml` that decodes as a spreadsheet): 87 documents publish a
        // header or footer, between them 96 distinct non-zero references, and
        // every one of the 96 names the *first* pool position holding its
        // bytes - no reference names a later duplicate and none points past the
        // pool. Where the bytes are absent from the pool the reference is not
        // this reader's case and keeps the shared-index path below.
        push_moxel_header_footer_slots_xml(&mut xml, slots, |source_format_ref| {
            if source_format_ref == 0 {
                return Some(0);
            }
            if let Some(published) = published_source_format(source_format_ref) {
                return Some(published);
            }
            let shared = spreadsheet.header_footer_format_index?;
            Some(
                output_format_index_map
                    .get(&shared)
                    .copied()
                    .unwrap_or(shared),
            )
        });
    }
    if spreadsheet.template_mode {
        xml.push_str("\t<templateMode>true</templateMode>\r\n");
    }
    if let Some(step_direction) = spreadsheet.step_direction {
        _ = write!(xml, "\t<stepDirection>{step_direction}</stepDirection>\r\n");
    }
    // The leading default-format record names format content, not a slot: the
    // published index is the pool position that carries the record's own bytes.
    // An empty default format is never materialized, so a document whose pool
    // holds no empty `<format/>` publishes nothing.
    //
    // Where several pool positions carry those bytes the platform names the one
    // whose *table* entry comes last. Evidence (native 1С:УТ 11.5.27.75, all 618
    // documents that publish `<defaultFormatIndex>`): 603 name a body that is
    // unique in the pool, where every reading agrees. In each of the remaining
    // 15 the named position is the one whose source-table entry is the last of
    // the equal ones - 11 of those happen to be the first pool position and 4
    // the second, so neither pool order alone accounts for them.
    let leading_default_format_body = spreadsheet.leading_default_format.as_ref().map(|format| {
        let mut body = String::new();
        push_moxel_format_body_xml(&mut body, spreadsheet, format, font_projection.as_ref());
        body
    });
    let last_source_published_format = |body: &String| -> Option<usize> {
        let equal = published_formats
            .iter()
            .enumerate()
            .filter(|(_, entry)| *entry == body)
            .map(|(at, _)| at + 1)
            .collect::<Vec<_>>();
        let first = equal.first().copied()?;
        if equal.len() == 1 || spreadsheet.internal_sources.is_empty() {
            return Some(first);
        }
        // Fall back to the first position wherever a candidate has no source of
        // its own: a partial ordering would be a guess.
        equal
            .iter()
            .map(|position| {
                output_format_indices
                    .get(position - 1)
                    .and_then(|internal| spreadsheet.internal_sources.get(internal - 1))
                    .map(|source| (*source, *position))
            })
            .collect::<Option<Vec<_>>>()
            .and_then(|sourced| sourced.into_iter().max())
            .map(|(_, position)| position)
            .or(Some(first))
    };
    let mut materialized_default_format = None;
    let published_default_format_index = match &leading_default_format_body {
        Some(body) => match last_source_published_format(body) {
            Some(at) => Some(at),
            None if body == EMPTY_MOXEL_FORMAT_XML => None,
            None => {
                materialized_default_format = Some(body.clone());
                Some(published_formats.len() + 1)
            }
        },
        None => spreadsheet
            .default_format_index
            .map(|default_format_index| {
                let position = output_format_index_map
                    .get(&default_format_index)
                    .copied()
                    .unwrap_or(default_format_index);
                first_equal_published_format(&published_formats, position)
            }),
    };
    if let Some(default_format_index) = published_default_format_index {
        _ = write!(
            xml,
            "\t<defaultFormatIndex>{default_format_index}</defaultFormatIndex>\r\n"
        );
    }
    if spreadsheet.height > 0 {
        _ = write!(xml, "\t<height>{}</height>\r\n", spreadsheet.height);
    }
    if !spreadsheet.vertical_groups.is_empty() {
        let vg_levels = spreadsheet
            .vertical_groups
            .iter()
            .map(|group| group.level + 1)
            .max()
            .unwrap_or(0);
        if vg_levels > 0 {
            _ = write!(xml, "\t<vgLevels>{vg_levels}</vgLevels>\r\n");
        }
    }
    _ = write!(xml, "\t<vgRows>{}</vgRows>\r\n", spreadsheet.height);
    for group in &spreadsheet.vertical_groups {
        push_moxel_group_xml(&mut xml, "vg", group);
    }
    // The column groups follow the row groups, with no count element of
    // their own: neither `Reports/ИсполнениеКонтрактовГОЗ/Templates/
    // ИсполнениеКонтрактов` (ERP УХ, one column group behind seven row
    // groups) nor `Catalogs/НастройкиДоступностиПоСостоянию/Templates/
    // НастройкиПолейКомандДокументПредприятия` (Документооборот КОРП, two
    // column groups and no row group) publishes an `hgLevels`/`hgColumns`
    // counterpart to `<vgLevels>`/`<vgRows>`, and all three column groups
    // store level 0.
    for group in &spreadsheet.horizontal_groups {
        push_moxel_group_xml(&mut xml, "hg", group);
    }
    for position in &spreadsheet.page_breaks.vertical {
        xml.push_str(&format!(
            "\t<verticalPageBreak>\r\n\t\t<position>{position}</position>\r\n\t</verticalPageBreak>\r\n"
        ));
    }
    for position in &spreadsheet.page_breaks.horizontal {
        xml.push_str(&format!(
            "\t<horizontalPageBreak>\r\n\t\t<position>{position}</position>\r\n\t</horizontalPageBreak>\r\n"
        ));
    }
    for merge in &spreadsheet.merges {
        push_moxel_merge_xml(&mut xml, merge);
    }
    for vertical_unmerge in &spreadsheet.vertical_unmerges {
        push_moxel_vertical_unmerge_xml(&mut xml, vertical_unmerge);
    }
    for horizontal_unmerge in &spreadsheet.horizontal_unmerges {
        push_moxel_horizontal_unmerge_xml(&mut xml, horizontal_unmerge);
    }
    for named_item in &spreadsheet.named_items {
        push_moxel_named_item_xml(&mut xml, named_item);
    }
    // Evidence (native 1С:УТ 11.5.27.75, all 1335 `Templates/*/Ext/
    // Template.xml`): where a document writes both, `<printSettings>` always
    // precedes `<printArea>` — 12 documents carry the pair and none inverts it.
    if let Some(print_settings) = &spreadsheet.print_settings
        && !print_settings.is_default_margins_only()
    {
        push_moxel_print_settings_xml(&mut xml, print_settings);
    }
    if let Some(print_area) = &spreadsheet.print_area {
        push_moxel_document_area_xml(&mut xml, "printArea", print_area);
    }
    // No document of the stand publishes both, so their relative order is not
    // measured; `<repeatRows>` is placed where the seven documents that publish
    // it put it - behind `<printSettings>`, ahead of the group/header colours.
    if let Some(repeat_rows) = &spreadsheet.repeat_rows {
        push_moxel_document_area_xml(&mut xml, "repeatRows", repeat_rows);
    }
    for (role, (tag, _)) in MOXEL_GROUP_HEADER_COLOR_ROLES.iter().enumerate() {
        if let Some(color) = &spreadsheet.group_header_colors[role] {
            push_moxel_group_header_color_xml(&mut xml, tag, color);
        }
    }
    for line in &spreadsheet.lines {
        push_moxel_line_xml(&mut xml, line);
    }
    if let Some(projection) = &font_projection {
        for slot in &projection.fonts {
            let font = spreadsheet.fonts.get(*slot).ok_or_else(|| {
                MxlDiagnostic::writer(
                    "mxl.writer.font",
                    format!("missing projected font slot {slot}"),
                )
            })?;
            push_moxel_font_xml(&mut xml, font);
        }
    } else {
        for font in &spreadsheet.fonts {
            push_moxel_font_xml(&mut xml, font);
        }
    }
    for body in published_formats
        .iter()
        .chain(materialized_default_format.iter())
    {
        xml.push_str(body);
    }
    for picture in &spreadsheet.pictures {
        push_moxel_picture_xml(&mut xml, picture);
    }
    if let Some(base_sheet) = &spreadsheet.base_sheet {
        let base_indices = moxel_output_format_indices(base_sheet);
        let base_map = moxel_output_format_index_map(&base_indices);
        let base_children =
            render_moxel_spreadsheet_children_xml(base_sheet, &base_indices, &base_map, policy)?;
        xml.push_str("\t<baseSheet>\r\n");
        for line in base_children.split_inclusive("\r\n") {
            xml.push('\t');
            xml.push_str(line);
        }
        xml.push_str("\t</baseSheet>\r\n");
        let method = spreadsheet
            .extension_method
            .unwrap_or(MoxelExtensionMethod::Merge)
            .as_xml_str();
        _ = write!(xml, "\t<extensionMethod>{method}</extensionMethod>\r\n");
    }
    Ok(xml)
}

fn moxel_palette_namespace_declaration() -> String {
    format!(" xmlns:pal=\"{PALETTE_COLORS_NS}\"")
}

/// A standalone colour emitter declares the namespace on its own element.
/// In a complete MOXCEL document the native XML declares it at the root,
/// before the style namespace.
fn moxel_bind_palette_at_document_root(mut xml: String) -> String {
    let binding = moxel_palette_namespace_declaration();
    let local = format!("{binding}>pal:");
    if let Some(root_style_at) = xml.find(" xmlns:style=")
        && xml.contains(&local)
    {
        let already_bound = xml[..root_style_at].contains(&binding);
        xml = xml.replace(&local, ">pal:");
        if !already_bound {
            xml.insert_str(root_style_at, &binding);
        }
    }
    xml
}

/// Emits a group/header color with its native document-local namespace.
///
/// The decoded palette uses `d3p1:` for web colors and `windows:` for Windows
/// colors; both become locally bound `d2p1` QNames here. Style references and
/// RGB literals keep their existing spelling and escaping. Format-level
/// colors are serialized separately with their native `d3p1` binding.
fn push_moxel_group_header_color_xml(xml: &mut String, tag: &str, color: &str) {
    let qualified = color
        .strip_prefix("d3p1:")
        .map(|name| ("web", name))
        .or_else(|| color.strip_prefix("windows:").map(|name| ("windows", name)));
    if let Some((namespace, name)) = qualified {
        _ = write!(
            xml,
            "\t<{tag} xmlns:d2p1=\"http://v8.1c.ru/8.1/data/ui/colors/{namespace}\">d2p1:{}</{tag}>\r\n",
            XmlText(name)
        );
    } else if let Some(name) = color.strip_prefix("pal:") {
        _ = write!(
            xml,
            "\t<{tag} xmlns:pal=\"{PALETTE_COLORS_NS}\">pal:{}</{tag}>\r\n",
            XmlText(name)
        );
    } else {
        _ = write!(xml, "\t<{tag}>{}</{tag}>\r\n", XmlText(color));
    }
}

pub fn moxel_output_format_count(spreadsheet: &MoxelSpreadsheet) -> usize {
    let max_column_format_index = spreadsheet
        .column_sets
        .iter()
        .flat_map(|column_set| {
            column_set
                .columns
                .iter()
                .map(|column| column.format_index)
                .chain(column_set.default_format_index)
        })
        .max()
        .unwrap_or(0);
    let max_row_or_cell_format_index = spreadsheet.rows.iter().fold(0usize, |max_index, row| {
        let row_max = row.cells.iter().fold(row.format_index, |cell_max, cell| {
            cell_max.max(cell.format_index).max(
                cell.note
                    .as_ref()
                    .map(|note| note.format_index)
                    .unwrap_or(0),
            )
        });
        max_index.max(row_max)
    });
    let max_drawing_format_index = spreadsheet
        .drawings
        .iter()
        .map(|drawing| drawing.format_index)
        .max()
        .unwrap_or(0);
    spreadsheet
        .default_format_index
        .unwrap_or(0)
        .max(spreadsheet.header_footer_format_index.unwrap_or(0))
        .max(spreadsheet.extra_formats.keys().copied().max().unwrap_or(0))
        .max(spreadsheet.column_formats.len() + spreadsheet.formats.len())
        .max(max_column_format_index)
        .max(max_row_or_cell_format_index)
        .max(max_drawing_format_index)
    // No floor: a document whose table is empty and whose records all name slot
    // 0 has no pool at all. Evidence (native 1С:УТ 11.5.27.75): none of the 683
    // standalone spreadsheet templates publishes an empty pool or a lone
    // `<format/>` - every one carries at least one populated entry, so the floor
    // never held a real document up - while two of the five distinct
    // spreadsheet blocks embedded in forms publish no `<format>` at all.
}

pub fn moxel_sparse_default_column_set_insertion_point(
    spreadsheet: &MoxelSpreadsheet,
    format_index: usize,
) -> Option<usize> {
    if !spreadsheet
        .column_sets
        .iter()
        .skip(1)
        .any(|column_set| column_set.default_format_index == Some(format_index))
    {
        return None;
    }
    let default_set = spreadsheet.column_sets.first()?;
    let mut seen = BTreeSet::new();
    Some(
        default_set
            .columns
            .iter()
            .filter(|column| seen.insert(column.format_index))
            .count(),
    )
}

pub fn moxel_sparse_source_output_order(spreadsheet: &MoxelSpreadsheet) -> Option<Vec<usize>> {
    let shared_default_format_index = spreadsheet.header_footer_format_index?;
    let selected_count = spreadsheet.column_formats.len();
    if selected_count == 0 {
        return None;
    }
    if spreadsheet.column_sets.len() == 1
        && shared_default_format_index > selected_count
        && spreadsheet
            .formats
            .get(shared_default_format_index - selected_count - 1)
            .is_some_and(MoxelFormat::is_empty)
        && spreadsheet
            .default_format_index
            .is_some_and(|index| index > shared_default_format_index)
    {
        let format_count = moxel_output_format_count(spreadsheet);
        let mut ordered = Vec::with_capacity(format_count);
        ordered.push(shared_default_format_index);
        for format_index in 1..=selected_count {
            ordered.push(format_index);
        }
        for format_index in (selected_count + 1)..=format_count {
            if format_index != shared_default_format_index {
                ordered.push(format_index);
            }
        }
        return Some(ordered);
    }
    if shared_default_format_index > selected_count
        && spreadsheet
            .column_sets
            .iter()
            .all(|column_set| column_set.default_format_index == Some(shared_default_format_index))
    {
        let format_count = moxel_output_format_count(spreadsheet);
        let mut ordered = Vec::with_capacity(format_count);
        ordered.push(shared_default_format_index);
        for format_index in 1..=selected_count {
            ordered.push(format_index);
        }
        for format_index in (selected_count + 1)..=format_count {
            if format_index != shared_default_format_index {
                ordered.push(format_index);
            }
        }
        return Some(ordered);
    }
    if spreadsheet.default_format_index.is_some() {
        return None;
    }
    if spreadsheet.column_sets.len() <= 1
        || !spreadsheet
            .column_sets
            .iter()
            .skip(1)
            .all(|column_set| column_set.default_format_index == Some(shared_default_format_index))
    {
        return None;
    }
    let default_set_selected_count = spreadsheet
        .column_sets
        .first()?
        .columns
        .iter()
        .map(|column| column.format_index)
        .collect::<BTreeSet<_>>()
        .len();
    let format_count = moxel_output_format_count(spreadsheet);
    let mut ordered = Vec::with_capacity(format_count);
    for format_index in 1..=default_set_selected_count.min(selected_count) {
        ordered.push(format_index);
    }
    if shared_default_format_index > 0 && shared_default_format_index <= format_count {
        ordered.push(shared_default_format_index);
    }
    for format_index in (default_set_selected_count + 1)..=selected_count {
        ordered.push(format_index);
    }
    for format_index in (selected_count + 1)..=format_count {
        if format_index != shared_default_format_index {
            ordered.push(format_index);
        }
    }
    Some(ordered)
}

pub fn moxel_output_format_indices(spreadsheet: &MoxelSpreadsheet) -> Vec<usize> {
    let format_count = moxel_output_format_count(spreadsheet);
    if let Some(ordered) = spreadsheet
        .first_use_pool
        .as_ref()
        .filter(|ordered| ordered.len() == format_count)
    {
        return ordered.clone();
    }
    if let Some(ordered) = spreadsheet
        .source_format_map
        .as_ref()
        .and_then(|source_format_map| source_format_map.output_internal_indices(format_count))
    {
        return ordered;
    }
    let source_column_format_offset = moxel_source_column_format_offset(&spreadsheet.column_sets);
    if (source_column_format_offset == 0 || spreadsheet.column_sets.len() > 1)
        && let Some(ordered) = moxel_sparse_source_output_order(spreadsheet)
    {
        return ordered;
    }
    if source_column_format_offset > 0 {
        let source_column_format_refs = moxel_source_column_format_refs(&spreadsheet.column_sets);
        if spreadsheet.column_formats.len() > source_column_format_refs.len() {
            let mut ordered = moxel_source_derived_internal_output_order(
                &spreadsheet.column_sets,
                spreadsheet.column_formats.len(),
                spreadsheet.formats.len(),
            );
            if spreadsheet.default_format_index.is_none()
                && let Some(extra_format_index) = spreadsheet.header_footer_format_index
                && let Some(insert_at) =
                    moxel_sparse_default_column_set_insertion_point(spreadsheet, extra_format_index)
            {
                if let Some(existing_pos) = ordered
                    .iter()
                    .position(|format_index| *format_index == extra_format_index)
                {
                    let format_index = ordered.remove(existing_pos);
                    ordered.insert(insert_at.min(ordered.len()), format_index);
                } else {
                    ordered.insert(insert_at.min(ordered.len()), extra_format_index);
                }
            }
            let mut seen_internal = ordered.iter().copied().collect::<BTreeSet<_>>();
            let mut push_internal = |format_index: usize| {
                if format_index > 0
                    && format_index <= format_count
                    && seen_internal.insert(format_index)
                {
                    ordered.push(format_index);
                }
            };
            for format_index in 1..=format_count {
                push_internal(format_index);
            }

            return ordered;
        }
        return (1..=format_count).collect();
    }
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::with_capacity(format_count);

    let mut push = |format_index: usize| {
        if format_index > 0 && format_index <= format_count && seen.insert(format_index) {
            ordered.push(format_index);
        }
    };

    let prioritize_shared_sparse_defaults = spreadsheet.default_format_index.is_none();
    for column_set in &spreadsheet.column_sets {
        if prioritize_shared_sparse_defaults
            && let Some(default_format_index) = column_set.default_format_index
        {
            push(default_format_index);
        }
        for column in &column_set.columns {
            push(column.format_index);
        }
    }
    for row in &spreadsheet.rows {
        push(row.format_index);
        for cell in &row.cells {
            push(cell.format_index);
            if let Some(note) = &cell.note {
                push(note.format_index);
            }
        }
    }
    for drawing in &spreadsheet.drawings {
        push(drawing.format_index);
    }
    if prioritize_shared_sparse_defaults
        && let Some(header_footer_format_index) = spreadsheet.header_footer_format_index
    {
        push(header_footer_format_index);
    }
    // The document-wide default format is a real reference, just like a row,
    // cell, or drawing. Native emits a standalone default before formats that
    // are only retained from the source palette. A default also used by the
    // header/footer belongs to that shared sparse palette instead, and keeps
    // its source position.
    if let Some(default_format_index) = spreadsheet.default_format_index
        && Some(default_format_index) != spreadsheet.header_footer_format_index
    {
        push(default_format_index);
    }
    for format_index in 1..=format_count {
        push(format_index);
    }

    ordered
}

pub fn moxel_output_format_index_map(output_indices: &[usize]) -> BTreeMap<usize, usize> {
    output_indices
        .iter()
        .enumerate()
        .map(|(new_index, old_index)| (*old_index, new_index + 1))
        .collect()
}

pub fn push_moxel_columns_xml(
    xml: &mut String,
    column_set: &MoxelColumnSet,
    output_format_index_map: &BTreeMap<usize, usize>,
    published_source_format: &dyn Fn(usize) -> Option<usize>,
) {
    xml.push_str("\t<columns>\r\n");
    if let Some(id) = &column_set.id {
        _ = write!(xml, "\t\t<id>{}</id>\r\n", XmlText(id));
    }
    // The stored reference decides whether the element exists at all: over all
    // 1810 column sets of the native corpus the 1734 that store 0 publish
    // nothing and the 76 that store anything else always publish. Its value is
    // the pool position carrying the referenced entry's bytes; a reference this
    // reader cannot place falls back to the internal slot it resolved to.
    if column_set.raw_default_format_index > 0
        && let Some(default_format_index) =
            published_source_format(column_set.raw_default_format_index).or_else(|| {
                column_set.default_format_index.map(|default_format_index| {
                    output_format_index_map
                        .get(&default_format_index)
                        .copied()
                        .unwrap_or(default_format_index)
                })
            })
    {
        _ = write!(
            xml,
            "\t\t<formatIndex>{default_format_index}</formatIndex>\r\n"
        );
    }
    _ = write!(xml, "\t\t<size>{}</size>\r\n", column_set.size);
    for column in &column_set.columns {
        let column_index = column.index;
        let format_index = output_format_index_map
            .get(&column.format_index)
            .copied()
            .unwrap_or(column.format_index);
        _ = write!(
            xml,
            "\t\t<columnsItem>\r\n\
\t\t\t<index>{column_index}</index>\r\n\
\t\t\t<column>\r\n\
\t\t\t\t<formatIndex>{format_index}</formatIndex>\r\n\
\t\t\t</column>\r\n\
\t\t</columnsItem>\r\n"
        );
    }
    xml.push_str("\t</columns>\r\n");
}

pub fn moxel_source_column_format_offset(column_sets: &[MoxelColumnSet]) -> usize {
    column_sets
        .iter()
        .flat_map(|column_set| column_set.columns.iter())
        .filter_map(|column| {
            column
                .source_format_index
                .and_then(|source| source.checked_sub(column.format_index))
        })
        .next()
        .unwrap_or(0)
}

pub fn moxel_source_column_format_refs(column_sets: &[MoxelColumnSet]) -> Vec<usize> {
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::new();
    for source_format_index in column_sets
        .iter()
        .filter_map(|column_set| column_set.source_default_format_index())
    {
        if source_format_index > 0 && seen.insert(source_format_index) {
            ordered.push(source_format_index);
        }
    }
    for column in column_sets
        .iter()
        .flat_map(|column_set| column_set.columns.iter())
    {
        let source_format_index = column.source_format_index.unwrap_or(column.format_index);
        if source_format_index > 0 && seen.insert(source_format_index) {
            ordered.push(source_format_index);
        }
    }
    ordered
}

pub fn remap_moxel_column_set_output_format_indices(
    column_sets: &mut [MoxelColumnSet],
    source_column_format_refs: &[usize],
) {
    if source_column_format_refs.is_empty() {
        return;
    }
    for column_set in column_sets.iter_mut() {
        if let Some(source_format_index) = column_set.source_default_format_index()
            && let Some(position) = source_column_format_refs
                .iter()
                .position(|candidate| *candidate == source_format_index)
        {
            column_set.default_format_index = Some(position + 1);
        }
    }
    for column in column_sets
        .iter_mut()
        .flat_map(|column_set| column_set.columns.iter_mut())
    {
        let source_format_index = column.source_format_index.unwrap_or(column.format_index);
        if let Some(position) = source_column_format_refs
            .iter()
            .position(|candidate| *candidate == source_format_index)
        {
            column.format_index = position + 1;
        }
    }
}

pub fn remap_moxel_row_or_cell_source_format_index(
    format_index: usize,
    source_column_format_refs: &[usize],
    is_row: bool,
) -> usize {
    if source_column_format_refs.is_empty() {
        return format_index;
    }
    if is_row {
        if format_index <= 1 {
            return format_index;
        }
    } else if format_index == 0 {
        return format_index;
    }
    let source_slot = format_index.saturating_sub(1);
    if let Some(position) = source_column_format_refs
        .iter()
        .position(|source_format_index| *source_format_index == source_slot)
    {
        return position + 1;
    }
    let removed_before = source_column_format_refs
        .iter()
        .filter(|source_format_index| **source_format_index < source_slot)
        .count();
    source_slot + source_column_format_refs.len() - removed_before
}

/// The pool position the platform gives a stored format reference.
///
/// Evidence (native 1С:УТ 11.5.27.75, read straight from the stored MOXCEL
/// bodies of all 683 spreadsheet templates): the published index of a stored
/// reference is the position that reference takes when the document is walked
/// in publication order - for every column set its own default reference and
/// then its columns, then for every row the row's reference followed by each
/// cell's and that cell's note's, then the drawings, then the document's own
/// default format, then the six header/footer records in the order the body
/// stores them - each source-table entry claiming the next pool position the
/// first time it is named, and the entries nothing names filling the tail in
/// table order.
///
/// Rebuilding every column, column-set default, row, cell, note and
/// header/footer reference of the corpus this way - including whether a row
/// publishes `<formatIndex>` at all - reproduces the platform in 670 of the 683
/// documents with no counterexample. The other 13 publish a pool this reader
/// cannot line up with a source table at all (its length is neither the table's
/// nor the table's plus the materialized default) and are left on their
/// previous path.
///
/// Returns the source-table positions in pool order together with the number of
/// positions that precede the document's own default format.
fn moxel_first_use_source_order(
    column_sets: &[MoxelColumnSet],
    rows: &[MoxelRow],
    drawings: &[MoxelDrawing],
    header_footer_slots: Option<&Vec<Option<MoxelHeaderFooter>>>,
    table_len: usize,
) -> Option<(Vec<usize>, usize)> {
    /// Claims the next pool position for a stored reference. A stored `0` names
    /// nothing; a reference past the table is not this reader's case.
    fn push(
        source_format_index: usize,
        table_len: usize,
        seen: &mut [bool],
        ordered: &mut Vec<usize>,
    ) -> bool {
        if source_format_index == 0 {
            return true;
        }
        if source_format_index > table_len {
            return false;
        }
        if !seen[source_format_index] {
            seen[source_format_index] = true;
            ordered.push(source_format_index);
        }
        true
    }

    if table_len == 0 {
        return None;
    }
    let mut seen = vec![false; table_len + 1];
    let mut ordered = Vec::with_capacity(table_len);
    for column_set in column_sets {
        if !push(
            column_set.raw_default_format_index,
            table_len,
            &mut seen,
            &mut ordered,
        ) {
            return None;
        }
        for column in &column_set.columns {
            let source_format_index = column.source_format_index.unwrap_or(column.format_index);
            if !push(source_format_index, table_len, &mut seen, &mut ordered) {
                return None;
            }
        }
    }
    // A row, cell or note keeps its stored reference offset by one, so that the
    // stored zero - "this record names no format" - stays distinguishable.
    for row in rows {
        let source_format_index = row.source_format_index.unwrap_or(0).saturating_sub(1);
        if !push(source_format_index, table_len, &mut seen, &mut ordered) {
            return None;
        }
        for cell in &row.cells {
            let source_format_index = cell.source_format_index.unwrap_or(0).saturating_sub(1);
            if !push(source_format_index, table_len, &mut seen, &mut ordered) {
                return None;
            }
            if let Some(note) = &cell.note
                && !push(
                    note.source_format_index.saturating_sub(1),
                    table_len,
                    &mut seen,
                    &mut ordered,
                )
            {
                return None;
            }
        }
    }
    for drawing in drawings {
        if !push(drawing.format_index, table_len, &mut seen, &mut ordered) {
            return None;
        }
    }
    let default_format_position = ordered.len();
    if let Some(slots) = header_footer_slots {
        for publication_slot in MOXEL_HEADER_FOOTER_PUBLICATION_ORDER {
            if let Some(Some(record)) = slots.get(publication_slot)
                && !push(record.source_format_ref, table_len, &mut seen, &mut ordered)
            {
                return None;
            }
        }
    }
    for source_format_index in 1..=table_len {
        push(source_format_index, table_len, &mut seen, &mut ordered);
    }
    (ordered.len() == table_len).then_some((ordered, default_format_position))
}

/// Source-table position -> internal slot: the inverse of `internal_sources`.
///
/// `None` where the split is not a bijection onto the table, which leaves the
/// document on its previous path rather than half-projected.
fn moxel_internal_by_source(internal_sources: &[usize]) -> Option<Vec<usize>> {
    let table_len = internal_sources.len();
    let mut inverse = vec![0usize; table_len + 1];
    for (offset, source_format_index) in internal_sources.iter().enumerate() {
        if *source_format_index == 0
            || *source_format_index > table_len
            || inverse[*source_format_index] != 0
        {
            return None;
        }
        inverse[*source_format_index] = offset + 1;
    }
    inverse
        .iter()
        .skip(1)
        .all(|internal| *internal != 0)
        .then_some(inverse)
}

/// Projects every stored reference onto the internal slot that carries it.
fn remap_moxel_sites_to_source_slots(
    column_sets: &mut [MoxelColumnSet],
    rows: &mut [MoxelRow],
    drawings: &mut [MoxelDrawing],
    internal_by_source: &[usize],
) {
    let slot = |source_format_index: usize| {
        internal_by_source
            .get(source_format_index)
            .copied()
            .unwrap_or(0)
    };
    for column_set in column_sets.iter_mut() {
        column_set.default_format_index = (column_set.raw_default_format_index > 0)
            .then(|| slot(column_set.raw_default_format_index));
        for column in column_set.columns.iter_mut() {
            let source_format_index = column.source_format_index.unwrap_or(column.format_index);
            column.format_index = slot(source_format_index);
        }
    }
    for row in rows.iter_mut() {
        row.format_index = slot(row.source_format_index.unwrap_or(0).saturating_sub(1));
        for cell in row.cells.iter_mut() {
            cell.format_index = slot(cell.source_format_index.unwrap_or(0).saturating_sub(1));
            if let Some(note) = &mut cell.note {
                note.format_index = slot(note.source_format_index.saturating_sub(1));
            }
        }
    }
    for drawing in drawings.iter_mut() {
        drawing.format_index = slot(drawing.format_index);
    }
}

pub fn moxel_internal_format_index_for_source_index(
    source_format_index: usize,
    column_format_len: usize,
    format_len: usize,
) -> Option<usize> {
    if source_format_index == 0 {
        return None;
    }
    let total_source_formats = column_format_len + format_len;
    if source_format_index > total_source_formats {
        return None;
    }
    let column_source_start = total_source_formats
        .saturating_sub(column_format_len)
        .saturating_add(1);
    if source_format_index >= column_source_start {
        return Some(source_format_index - column_source_start + 1);
    }
    Some(column_format_len + source_format_index)
}

pub fn moxel_internal_format_index_for_sparse_source_index(
    source_format_index: usize,
    source_column_format_refs: &[usize],
    column_format_len: usize,
    format_len: usize,
) -> Option<usize> {
    if source_format_index == 0 {
        return None;
    }
    let total_source_formats = column_format_len + format_len;
    if source_format_index > total_source_formats {
        return None;
    }
    if let Some(position) = source_column_format_refs
        .iter()
        .position(|candidate| *candidate == source_format_index)
    {
        return Some(position + 1);
    }
    let removed_before = source_column_format_refs
        .iter()
        .filter(|candidate| **candidate < source_format_index)
        .count();
    Some(source_column_format_refs.len() + source_format_index - removed_before)
}

pub fn moxel_source_derived_internal_output_order(
    column_sets: &[MoxelColumnSet],
    column_format_len: usize,
    format_len: usize,
) -> Vec<usize> {
    let total_source_formats = column_format_len + format_len;
    let mut seen_sources = BTreeSet::new();
    let mut seen_internal = BTreeSet::new();
    let mut ordered = Vec::with_capacity(total_source_formats.max(1));

    let mut push_source = |source_format_index: usize| {
        if source_format_index == 0
            || source_format_index > total_source_formats
            || !seen_sources.insert(source_format_index)
        {
            return;
        }
        if let Some(format_index) = moxel_internal_format_index_for_source_index(
            source_format_index,
            column_format_len,
            format_len,
        ) && seen_internal.insert(format_index)
        {
            ordered.push(format_index);
        }
    };

    for column in column_sets
        .iter()
        .flat_map(|column_set| column_set.columns.iter())
    {
        push_source(column.source_format_index.unwrap_or(column.format_index));
    }
    for source_format_index in 1..=total_source_formats {
        push_source(source_format_index);
    }

    ordered
}

pub fn remap_moxel_column_set_internal_format_indices(
    column_sets: &mut [MoxelColumnSet],
    column_format_len: usize,
    format_len: usize,
) {
    for column_set in column_sets.iter_mut() {
        if let Some(source_format_index) = column_set.source_default_format_index()
            && let Some(format_index) = moxel_internal_format_index_for_source_index(
                source_format_index,
                column_format_len,
                format_len,
            )
        {
            column_set.default_format_index = Some(format_index);
        }
    }
    for column in column_sets
        .iter_mut()
        .flat_map(|column_set| column_set.columns.iter_mut())
    {
        let Some(source_format_index) = column.source_format_index else {
            continue;
        };
        if let Some(format_index) = moxel_internal_format_index_for_source_index(
            source_format_index,
            column_format_len,
            format_len,
        ) {
            column.format_index = format_index;
        }
    }
}

pub fn remap_moxel_column_set_sparse_internal_format_indices(
    column_sets: &mut [MoxelColumnSet],
    source_column_format_refs: &[usize],
    column_format_len: usize,
    format_len: usize,
) {
    for column_set in column_sets.iter_mut() {
        if let Some(source_format_index) = column_set.source_default_format_index()
            && let Some(format_index) = moxel_internal_format_index_for_sparse_source_index(
                source_format_index,
                source_column_format_refs,
                column_format_len,
                format_len,
            )
        {
            column_set.default_format_index = Some(format_index);
        }
    }
    for column in column_sets
        .iter_mut()
        .flat_map(|column_set| column_set.columns.iter_mut())
    {
        let Some(source_format_index) = column.source_format_index else {
            continue;
        };
        if let Some(format_index) = moxel_internal_format_index_for_sparse_source_index(
            source_format_index,
            source_column_format_refs,
            column_format_len,
            format_len,
        ) {
            column.format_index = format_index;
        }
    }
}

fn moxel_source_format_refs_are_complete(
    source_format_map: &MoxelSourceFormatMap,
    column_sets: &[MoxelColumnSet],
    rows: &[MoxelRow],
    drawings: &[MoxelDrawing],
    _header_footer_format_ref: Option<usize>,
) -> bool {
    let direct_ref_is_valid = |source_format_index: usize| {
        source_format_index == 0
            || source_format_map
                .internal_for_source(source_format_index)
                .is_some()
    };
    let row_ref_is_valid = |source_format_index: usize| {
        source_format_index <= 1
            || source_format_map
                .internal_for_source(source_format_index - 1)
                .is_some()
    };
    let cell_ref_is_valid = |source_format_index: usize| {
        source_format_index == 0
            || (source_format_index > 1
                && source_format_map
                    .internal_for_source(source_format_index - 1)
                    .is_some())
    };

    column_sets.iter().all(|column_set| {
        column_set
            .source_default_format_index()
            .is_none_or(direct_ref_is_valid)
            && column_set
                .columns
                .iter()
                .all(|column| column.source_format_index.is_none_or(direct_ref_is_valid))
    }) && rows.iter().all(|row| {
        row.source_format_index.is_none_or(row_ref_is_valid)
            && row.cells.iter().all(|cell| {
                cell.source_format_index.is_none_or(cell_ref_is_valid)
                    && cell
                        .note
                        .as_ref()
                        .is_none_or(|note| cell_ref_is_valid(note.source_format_index))
            })
    }) && drawings.iter().all(|drawing| {
        drawing.format_index == 0
            || source_format_map.internal_for_source(drawing.format_index)
                == Some(drawing.format_index)
    })
}

fn remap_moxel_column_set_source_format_indices(
    column_sets: &mut [MoxelColumnSet],
    source_format_map: &MoxelSourceFormatMap,
) {
    for column_set in column_sets {
        if let Some(source_format_index) = column_set.source_default_format_index()
            && let Some(format_index) = source_format_map.internal_for_source(source_format_index)
        {
            column_set.default_format_index = Some(format_index);
        }
        for column in &mut column_set.columns {
            let Some(source_format_index) = column.source_format_index else {
                continue;
            };
            if source_format_index == 0 {
                column.format_index = 0;
            } else if let Some(format_index) =
                source_format_map.internal_for_source(source_format_index)
            {
                column.format_index = format_index;
            }
        }
    }
}

fn remap_moxel_row_and_cell_source_format_indices(
    rows: &mut [MoxelRow],
    source_format_map: &MoxelSourceFormatMap,
) {
    for row in rows {
        if let Some(source_format_index) = row.source_format_index {
            if source_format_index <= 1 {
                // Raw row slot zero means that no row format was specified. Keep
                // that sentinel outside the typed source/internal slot map.
                row.format_index = 0;
            } else if let Some(format_index) =
                source_format_map.internal_for_source(source_format_index - 1)
            {
                row.format_index = format_index;
            }
        }
        for cell in &mut row.cells {
            if let Some(source_format_index) = cell.source_format_index {
                if source_format_index == 0 {
                    cell.format_index = 0;
                } else if let Some(format_index) =
                    source_format_map.internal_for_source(source_format_index - 1)
                {
                    cell.format_index = format_index;
                }
            }
            if let Some(note) = &mut cell.note {
                if note.source_format_index == 0 {
                    note.format_index = 0;
                } else if let Some(format_index) =
                    source_format_map.internal_for_source(note.source_format_index - 1)
                {
                    note.format_index = format_index;
                }
            }
        }
    }
}

pub fn remap_moxel_row_and_cell_sparse_source_format_indices(
    rows: &mut [MoxelRow],
    source_column_format_refs: &[usize],
    output_indices: &[usize],
) {
    let output_to_internal = output_indices
        .iter()
        .enumerate()
        .map(|(index, internal)| (index + 1, *internal))
        .collect::<BTreeMap<_, _>>();
    for row in rows {
        if let Some(source_format_index) = row.source_format_index {
            let output_index = remap_moxel_row_or_cell_source_format_index(
                source_format_index,
                source_column_format_refs,
                true,
            );
            if let Some(format_index) = output_to_internal.get(&output_index).copied() {
                row.format_index = format_index;
            }
        }
        for cell in &mut row.cells {
            if let Some(source_format_index) = cell.source_format_index {
                let output_index = remap_moxel_row_or_cell_source_format_index(
                    source_format_index,
                    source_column_format_refs,
                    false,
                );
                if let Some(format_index) = output_to_internal.get(&output_index).copied() {
                    cell.format_index = format_index;
                }
            }
            if let Some(note) = &mut cell.note {
                let output_index = remap_moxel_row_or_cell_source_format_index(
                    note.source_format_index,
                    source_column_format_refs,
                    false,
                );
                if let Some(format_index) = output_to_internal.get(&output_index).copied() {
                    note.format_index = format_index;
                }
            }
        }
    }
}

pub fn moxel_sparse_body_source_format_offset(
    rows: &[MoxelRow],
    source_column_format_refs: &[usize],
) -> usize {
    let first_body_source_slot = rows
        .iter()
        .flat_map(|row| {
            row.source_format_index
                .into_iter()
                .chain(row.cells.iter().flat_map(|cell| {
                    cell.source_format_index
                        .into_iter()
                        .chain(cell.note.as_ref().map(|note| note.source_format_index))
                }))
        })
        .filter(|source_format_index| *source_format_index > 1)
        .map(|source_format_index| source_format_index - 1)
        .min()
        .unwrap_or(1);
    if first_body_source_slot <= 1
        || source_column_format_refs
            .iter()
            .any(|source_format_index| *source_format_index <= first_body_source_slot)
    {
        return 0;
    }
    first_body_source_slot - 1
}

pub fn moxel_sparse_source_font_format_indices(
    column_format_count: usize,
    format_count: usize,
    source_body_offset: usize,
) -> Option<Vec<usize>> {
    let reserved_body_end = column_format_count.checked_add(source_body_offset)?;
    if reserved_body_end > format_count {
        return None;
    }
    let first_body_format = reserved_body_end.checked_add(1)?;
    Some(
        (first_body_format..=format_count)
            .chain((column_format_count + 1)..first_body_format)
            .chain(1..=column_format_count)
            .collect(),
    )
}

pub fn remap_moxel_row_and_cell_sparse_internal_format_indices(
    rows: &mut [MoxelRow],
    source_column_format_refs: &[usize],
    column_format_len: usize,
    format_len: usize,
    source_body_offset: usize,
) {
    for row in rows {
        if let Some(source_format_index) = row.source_format_index {
            if source_format_index <= 1 {
                row.format_index = source_format_index;
            } else if let Some(format_index) = moxel_internal_format_index_for_sparse_source_index(
                source_format_index
                    .saturating_sub(1)
                    .saturating_sub(source_body_offset),
                source_column_format_refs,
                column_format_len,
                format_len,
            ) {
                row.format_index = format_index;
            }
        }
        for cell in &mut row.cells {
            if let Some(source_format_index) = cell.source_format_index {
                if source_format_index == 0 {
                    cell.format_index = 0;
                } else if let Some(format_index) =
                    moxel_internal_format_index_for_sparse_source_index(
                        source_format_index
                            .saturating_sub(1)
                            .saturating_sub(source_body_offset),
                        source_column_format_refs,
                        column_format_len,
                        format_len,
                    )
                {
                    cell.format_index = format_index;
                }
            }
            if let Some(note) = &mut cell.note {
                if note.source_format_index == 0 {
                    note.format_index = 0;
                } else if let Some(format_index) =
                    moxel_internal_format_index_for_sparse_source_index(
                        note.source_format_index
                            .saturating_sub(1)
                            .saturating_sub(source_body_offset),
                        source_column_format_refs,
                        column_format_len,
                        format_len,
                    )
                {
                    note.format_index = format_index;
                }
            }
        }
    }
}

pub fn remap_moxel_row_and_cell_output_format_indices(
    rows: &mut [MoxelRow],
    source_column_format_refs: &[usize],
) {
    for row in rows {
        if let Some(source_format_index) = row.source_format_index {
            row.format_index = remap_moxel_row_or_cell_source_format_index(
                source_format_index,
                source_column_format_refs,
                true,
            );
        }
        for cell in &mut row.cells {
            if let Some(source_format_index) = cell.source_format_index {
                cell.format_index = remap_moxel_row_or_cell_source_format_index(
                    source_format_index,
                    source_column_format_refs,
                    false,
                );
            }
            if let Some(note) = &mut cell.note {
                note.format_index = remap_moxel_row_or_cell_source_format_index(
                    note.source_format_index,
                    source_column_format_refs,
                    false,
                );
            }
        }
    }
}

fn remap_moxel_leading_source_column_format_indices(rows: &mut [MoxelRow]) {
    for row in rows {
        if let Some(source_format_index) = row.source_format_index {
            row.format_index = if source_format_index <= 1 {
                source_format_index
            } else {
                source_format_index - 1
            };
        }
        for cell in &mut row.cells {
            if let Some(source_format_index) = cell.source_format_index {
                cell.format_index = source_format_index.saturating_sub(1);
            }
            if let Some(note) = &mut cell.note {
                note.format_index = note.source_format_index.saturating_sub(1);
            }
        }
    }
}

pub fn normalize_moxel_zero_column_format_refs(rows: &mut [MoxelRow]) {
    for row in rows {
        if row.format_index > 0 {
            row.format_index -= 1;
        }
        row.source_format_index = Some(row.format_index);
        for cell in &mut row.cells {
            if cell.format_index > 0 {
                cell.format_index -= 1;
            }
            cell.source_format_index = if cell.format_index == 0 {
                None
            } else {
                Some(cell.format_index)
            };
            if let Some(note) = &mut cell.note {
                note.format_index = note.format_index.saturating_sub(1);
                note.source_format_index = note.format_index;
            }
        }
    }
}

pub fn restore_moxel_source_format_refs_without_format_table(rows: &mut [MoxelRow]) {
    for row in rows {
        if let Some(source_format_index) = row.source_format_index {
            row.format_index = source_format_index;
        }
        for cell in &mut row.cells {
            if let Some(source_format_index) = cell.source_format_index {
                cell.format_index = source_format_index;
            }
            if let Some(note) = &mut cell.note {
                note.format_index = note.source_format_index;
            }
        }
    }
}

pub fn moxel_uses_sparse_source_format_refs(
    column_sets: &[MoxelColumnSet],
    column_count: usize,
    _rows: &[MoxelRow],
    _default_format: &MoxelFormat,
    _default_format_width: Option<usize>,
) -> bool {
    let column_format_slots = moxel_column_format_slots(column_sets, column_count);
    column_sets
        .iter()
        .flat_map(|column_set| column_set.columns.iter())
        .filter_map(|column| column.source_format_index)
        .any(|source_format_index| source_format_index > column_format_slots)
}

/// Writes the header/footer slots the document publishes.
///
/// `output_format_index` projects a non-zero stored reference onto the published
/// `<format>` table and returns `None` when that projection is not evidenced, in
/// which case the slot is left out rather than published with an invented index.
/// The language block the record names. A record this reader cannot spell
/// keeps the single block the writer used to emit unconditionally.
fn push_moxel_language_settings_xml(xml: &mut String, settings: Option<&MoxelLanguageSettings>) {
    let (current, default, infos) = match settings {
        Some(MoxelLanguageSettings::Placeholder) => return,
        Some(MoxelLanguageSettings::Named {
            current,
            default,
            infos,
        }) => (current.as_str(), default.as_str(), infos.as_slice()),
        None => ("ru", "ru", [].as_slice()),
    };
    xml.push_str("\t<languageSettings>\r\n");
    push_moxel_language_text(xml, "currentLanguage", current);
    push_moxel_language_text(xml, "defaultLanguage", default);
    if settings.is_none() {
        xml.push_str(
            "\t\t<languageInfo>\r\n\
\t\t\t<id>ru</id>\r\n\
\t\t\t<code>Русский</code>\r\n\
\t\t\t<description>Русский</description>\r\n\
\t\t</languageInfo>\r\n",
        );
    }
    for info in infos {
        xml.push_str("\t\t<languageInfo>\r\n");
        _ = write!(xml, "\t\t\t<id>{}</id>\r\n", XmlText(&info.id));
        _ = write!(xml, "\t\t\t<code>{}</code>\r\n", XmlText(&info.code));
        // A configured language with no translated name (typically `en`
        // when only its `ru` name is filled in) self-closes: the platform
        // writes `<description/>`, never `<description></description>`.
        if info.description.is_empty() {
            xml.push_str("\t\t\t<description/>\r\n");
        } else {
            _ = write!(
                xml,
                "\t\t\t<description>{}</description>\r\n",
                XmlText(&info.description)
            );
        }
        xml.push_str("\t\t</languageInfo>\r\n");
    }
    xml.push_str("\t</languageSettings>\r\n");
}

fn push_moxel_language_text(xml: &mut String, tag: &str, value: &str) {
    if value.is_empty() {
        _ = write!(xml, "\t\t<{tag}/>\r\n");
        return;
    }
    _ = write!(xml, "\t\t<{tag}>{}</{tag}>\r\n", XmlText(value));
}

fn push_moxel_header_footer_slots_xml(
    xml: &mut String,
    slots: &[Option<MoxelHeaderFooter>],
    output_format_index: impl Fn(usize) -> Option<usize>,
) {
    for (tag, slot) in MOXEL_HEADER_FOOTER_TAGS.iter().zip(slots) {
        let Some(record) = slot else {
            continue;
        };
        let Some(format_index) = output_format_index(record.source_format_ref) else {
            continue;
        };
        _ = write!(xml, "\t<{tag}>\r\n");
        _ = write!(xml, "\t\t<f>{format_index}</f>\r\n");
        match record.text_kind {
            MoxelHeaderFooterText::Absent => {}
            MoxelHeaderFooterText::Plain => {
                push_moxel_header_footer_text_xml(xml, "tl", &record.text);
            }
            MoxelHeaderFooterText::Formatted => {
                push_moxel_header_footer_text_xml(xml, "tfl", &record.text);
            }
        }
        _ = write!(xml, "\t</{tag}>\r\n");
    }
}

fn push_moxel_header_footer_text_xml(xml: &mut String, tag: &str, values: &[MoxelLocalizedValue]) {
    if values.is_empty() {
        _ = write!(xml, "\t\t<{tag}/>\r\n");
        return;
    }
    _ = write!(xml, "\t\t<{tag}>\r\n");
    for value in values {
        xml.push_str("\t\t\t<v8:item>\r\n");
        _ = write!(
            xml,
            "\t\t\t\t<v8:lang>{}</v8:lang>\r\n",
            XmlElementText(&value.lang)
        );
        _ = write!(
            xml,
            "\t\t\t\t<v8:content>{}</v8:content>\r\n",
            XmlElementText(&value.content)
        );
        xml.push_str("\t\t\t</v8:item>\r\n");
    }
    _ = write!(xml, "\t\t</{tag}>\r\n");
}

pub fn push_moxel_print_settings_xml(xml: &mut String, settings: &MoxelPrintSettings) {
    xml.push_str("\t<printSettings>\r\n");
    push_moxel_format_text(xml, "pageOrientation", settings.page_orientation);
    push_moxel_format_usize(xml, "scale", settings.scale);
    push_moxel_format_bool(xml, "collate", settings.collate);
    push_moxel_format_usize(xml, "copies", settings.copies);
    push_moxel_format_usize(xml, "perPage", settings.per_page);
    push_moxel_format_usize(xml, "topMargin", settings.top_margin);
    push_moxel_format_usize(xml, "leftMargin", settings.left_margin);
    push_moxel_format_usize(xml, "bottomMargin", settings.bottom_margin);
    push_moxel_format_usize(xml, "rightMargin", settings.right_margin);
    push_moxel_format_usize(xml, "headerSize", settings.header_size);
    push_moxel_format_usize(xml, "footerSize", settings.footer_size);
    push_moxel_format_bool(xml, "fitToPage", settings.fit_to_page);
    push_moxel_format_bool(xml, "blackAndWhite", settings.black_and_white);
    push_moxel_format_text(xml, "printerName", settings.printer_name.as_deref());
    push_moxel_format_usize(xml, "paper", settings.paper);
    push_moxel_format_text(xml, "pageSize", settings.page_size.as_deref());
    push_moxel_format_usize(xml, "paperSource", settings.paper_source);
    push_moxel_format_text(xml, "pageWidth", settings.page_width.as_deref());
    push_moxel_format_text(xml, "pageHeight", settings.page_height.as_deref());
    push_moxel_format_text(xml, "duplexType", settings.duplex_type);
    push_moxel_format_text(
        xml,
        "pagePlacementAlternation",
        settings.page_placement_alternation,
    );
    push_moxel_format_usize(xml, "firstPageNumber", settings.first_page_number);
    xml.push_str("\t</printSettings>\r\n");
}

impl MoxelPrintSettings {
    pub fn is_default_margins_only(&self) -> bool {
        self.page_orientation.is_none()
            && self.scale.is_none()
            && self.collate.is_none()
            && self.copies.is_none()
            && self.per_page.is_none()
            && self.top_margin == Some(1000)
            && self.left_margin == Some(1000)
            && self.bottom_margin == Some(1000)
            && self.right_margin == Some(1000)
            && self.header_size == Some(1000)
            && self.footer_size == Some(1000)
            && self.fit_to_page.is_none()
            && self.black_and_white.is_none()
            && self.printer_name.is_none()
            && self.paper.is_none()
            && self.page_size.is_none()
            && self.paper_source.is_none()
            && self.page_width.is_none()
            && self.page_height.is_none()
            && self.duplex_type.is_none()
            && self.page_placement_alternation.is_none()
            && self.first_page_number.is_none()
    }
}

/// Writes one `<format>` with the decoded font slot verbatim.  Production
/// rendering goes through the font projection below; this entry point exists
/// for format-level unit coverage.
#[doc(hidden)]
pub fn push_moxel_format_xml(
    xml: &mut String,
    spreadsheet: &MoxelSpreadsheet,
    format_index: usize,
) {
    push_moxel_format_xml_with_fonts(xml, spreadsheet, format_index, None);
}

fn push_moxel_format_xml_with_fonts(
    xml: &mut String,
    spreadsheet: &MoxelSpreadsheet,
    format_index: usize,
    font_projection: Option<&MoxelFontProjection>,
) {
    push_moxel_format_body_xml(
        xml,
        spreadsheet,
        &moxel_format_for_index(spreadsheet, format_index),
        font_projection,
    );
}

fn push_moxel_format_body_xml(
    xml: &mut String,
    spreadsheet: &MoxelSpreadsheet,
    format: &MoxelFormat,
    font_projection: Option<&MoxelFontProjection>,
) {
    if format.is_empty() {
        xml.push_str(EMPTY_MOXEL_FORMAT_XML);
        return;
    };
    // Without an admitted projection the decoded slot is written verbatim.
    let font = match font_projection {
        Some(projection) => projection.font(format.font),
        None => format.font,
    };
    xml.push_str("\t<format>\r\n");
    // The drawing members lead the element, ahead of `font`. Evidence (native
    // 1С:УТ 11.5.27.75): every record that publishes both `drawingBorder` and
    // `font` writes `drawingBorder` first - 9 records over 5 documents, none
    // inverted - and the three that publish `print` write it ahead of that.
    push_moxel_format_bool(xml, "print", format.print);
    push_moxel_format_usize(xml, "drawingBorder", format.drawing_border);
    if let Some(mask) = format.drawing_have_borders {
        for (bit, tag) in MOXEL_DRAWING_HAVE_BORDER_TAGS.iter().enumerate() {
            push_moxel_format_bool(xml, tag, Some(mask >> bit & 1 == 1));
        }
    }
    push_moxel_format_usize(xml, "font", font);
    push_moxel_format_usize(xml, "border", format.border);
    if format.border.is_none() {
        push_moxel_format_usize(xml, "leftBorder", format.left_border);
        push_moxel_format_usize(xml, "topBorder", format.top_border);
        push_moxel_format_usize(xml, "rightBorder", format.right_border);
        push_moxel_format_usize(xml, "bottomBorder", format.bottom_border);
    }
    push_moxel_format_i32(xml, "height", format.height);
    push_moxel_format_color(xml, "borderColor", format.border_color.as_deref());
    push_moxel_format_usize(xml, "width", format.width);
    push_moxel_format_bool(xml, "autoWidthCalculation", format.auto_width_calculation);
    push_moxel_format_usize(xml, "widthWeightFactor", format.width_weight_factor);
    push_moxel_format_text(xml, "horizontalAlignment", format.horizontal_alignment);
    push_moxel_format_text(xml, "verticalAlignment", format.vertical_alignment);
    push_moxel_format_color(xml, "textColor", format.text_color.as_deref());
    push_moxel_format_color(xml, "backColor", format.back_color.as_deref());
    push_moxel_format_color(xml, "patternColor", format.pattern_color.as_deref());
    push_moxel_format_text(xml, "pattern", format.pattern);
    push_moxel_format_text(xml, "textPlacement", format.text_placement);
    push_moxel_format_text(xml, "fillType", format.fill_type);
    if let Some(protection) = format.protection {
        _ = write!(xml, "\t\t<protection>{protection}</protection>\r\n");
    }
    if let Some(hidden) = format.hidden {
        _ = write!(xml, "\t\t<hidden>{hidden}</hidden>\r\n");
    }
    push_moxel_format_usize(xml, "textOrientation", format.text_orientation);
    push_moxel_format_text(xml, "detailsUse", format.details_use);
    if let Some(by_selected_columns) = format.by_selected_columns {
        _ = write!(
            xml,
            "\t\t<bySelectedColumns>{by_selected_columns}</bySelectedColumns>\r\n"
        );
    }
    if let Some(mark_negatives) = format.mark_negatives {
        _ = write!(
            xml,
            "\t\t<markNegatives>{mark_negatives}</markNegatives>\r\n"
        );
    }
    if let Some(contains_value) = format.contains_value {
        _ = write!(
            xml,
            "\t\t<containsValue>{contains_value}</containsValue>\r\n"
        );
    }
    if let Some(value_type) = format
        .value_type_index
        .and_then(|index| spreadsheet.value_types.get(index))
    {
        push_moxel_value_type_xml(xml, value_type);
    }
    push_moxel_localized_values_xml(
        xml,
        "format",
        &format.number_format,
        format.number_format_present,
    );
    if let Some(control_type) = format
        .control_type_index
        .and_then(|index| spreadsheet.control_types.get(index))
    {
        _ = write!(xml, "\t\t<controlType>{control_type}</controlType>\r\n");
    }
    if let Some(hyper_link) = format.hyper_link {
        _ = write!(xml, "\t\t<hyperLink>{hyper_link}</hyperLink>\r\n");
    }
    if let Some(auto_mark_incomplete) = format.auto_mark_incomplete {
        _ = write!(
            xml,
            "\t\t<autoMarkIncomplete>{auto_mark_incomplete}</autoMarkIncomplete>\r\n"
        );
    }
    if let Some(mark_incomplete) = format.mark_incomplete {
        _ = write!(
            xml,
            "\t\t<markIncomplete>{mark_incomplete}</markIncomplete>\r\n"
        );
    }
    push_moxel_format_usize(xml, "indent", format.indent);
    push_moxel_format_usize(xml, "autoIndent", format.auto_indent);
    push_moxel_localized_values_xml(
        xml,
        "editFormat",
        &format.edit_format,
        format.edit_format_present,
    );
    push_moxel_format_text(xml, "columnSizeChange", format.column_size_change);
    if let Some(mask) = format
        .mask_index
        .and_then(|index| spreadsheet.mask_refs.get(index))
    {
        push_moxel_localized_values_xml(xml, "mask", mask, true);
    }
    push_moxel_format_usize(xml, "picIndex", format.pic_index);
    push_moxel_format_text(xml, "pictureSizeMode", format.picture_size_mode);
    push_moxel_format_text(
        xml,
        "picHorizontalAlignment",
        format.pic_horizontal_alignment,
    );
    push_moxel_format_text(xml, "picVerticalAlignment", format.pic_vertical_alignment);
    push_moxel_format_text(xml, "textPosition", format.text_position);
    push_moxel_format_usize(xml, "leftMargin", format.left_margin);
    push_moxel_format_usize(xml, "topMargin", format.top_margin);
    push_moxel_format_usize(xml, "rightMargin", format.right_margin);
    push_moxel_format_usize(xml, "bottomMargin", format.bottom_margin);
    xml.push_str("\t</format>\r\n");
}

/// Writes a declared value type.
///
/// The descriptors' own `<v8:Type>` lines come first, in the order the record
/// stores them, and the qualifier blocks follow. Qualifier order is fixed by
/// the schema, not by the record: over all 161 290 `.xml` files of the eight
/// native trees, every one of the 803 published blocks carrying two or more
/// qualifiers spells them as a subsequence of `NumberQualifiers`,
/// `StringQualifiers`, `DateQualifiers` (482 `N+S+D`, 147 `N+D`, 101 `N+S`,
/// 73 `S+D`) with no other permutation, and blocks whose `<v8:Type>` run
/// starts with `xs:string` sit on both sides of that split -- so the two
/// orders are independent.
pub fn push_moxel_value_type_xml(xml: &mut String, value_type: &MoxelValueType) {
    if value_type.items.is_empty() {
        xml.push_str("\t\t<valueType/>\r\n");
        return;
    }
    xml.push_str("\t\t<valueType>\r\n");
    for item in &value_type.items {
        match item {
            MoxelValueTypeItem::Boolean => xml.push_str("\t\t\t<v8:Type>xs:boolean</v8:Type>\r\n"),
            MoxelValueTypeItem::String { .. } => {
                xml.push_str("\t\t\t<v8:Type>xs:string</v8:Type>\r\n")
            }
            MoxelValueTypeItem::Number { .. } => {
                xml.push_str("\t\t\t<v8:Type>xs:decimal</v8:Type>\r\n")
            }
            MoxelValueTypeItem::Date { .. } => {
                xml.push_str("\t\t\t<v8:Type>xs:dateTime</v8:Type>\r\n")
            }
            MoxelValueTypeItem::ConfigRef(reference) => {
                _ = write!(
                    xml,
                    "\t\t\t<v8:Type xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">\
                 d4p1:{}</v8:Type>\r\n",
                    XmlElementText(reference)
                )
            }
            MoxelValueTypeItem::TypeId(uuid) => {
                _ = write!(xml, "\t\t\t<v8:TypeId>{uuid}</v8:TypeId>\r\n")
            }
            MoxelValueTypeItem::ConfigTypeSet(reference) => {
                _ = write!(
                    xml,
                    "\t\t\t<v8:TypeSet xmlns:d4p1=\"http://v8.1c.ru/8.1/data/enterprise/current-config\">d4p1:{reference}</v8:TypeSet>\r\n"
                );
            }
        }
    }
    for item in &value_type.items {
        if let MoxelValueTypeItem::Number {
            digits,
            fraction_digits,
            allowed_sign,
        } = item
        {
            _ = write!(
                xml,
                "\t\t\t<v8:NumberQualifiers>\r\n\
                 \t\t\t\t<v8:Digits>{digits}</v8:Digits>\r\n\
                 \t\t\t\t<v8:FractionDigits>{fraction_digits}</v8:FractionDigits>\r\n\
                 \t\t\t\t<v8:AllowedSign>{allowed_sign}</v8:AllowedSign>\r\n\
                 \t\t\t</v8:NumberQualifiers>\r\n"
            );
        }
    }
    for item in &value_type.items {
        if let MoxelValueTypeItem::String {
            length,
            allowed_length,
        } = item
        {
            _ = write!(
                xml,
                "\t\t\t<v8:StringQualifiers>\r\n\
                 \t\t\t\t<v8:Length>{length}</v8:Length>\r\n\
                 \t\t\t\t<v8:AllowedLength>{allowed_length}</v8:AllowedLength>\r\n\
                 \t\t\t</v8:StringQualifiers>\r\n"
            );
        }
    }
    for item in &value_type.items {
        if let MoxelValueTypeItem::Date { fractions } = item {
            _ = write!(
                xml,
                "\t\t\t<v8:DateQualifiers>\r\n\
                 \t\t\t\t<v8:DateFractions>{fractions}</v8:DateFractions>\r\n\
                 \t\t\t</v8:DateQualifiers>\r\n"
            );
        }
    }
    xml.push_str("\t\t</valueType>\r\n");
}

pub fn push_moxel_localized_values_xml(
    xml: &mut String,
    tag: &str,
    values: &[MoxelLocalizedValue],
    present: bool,
) {
    if values.is_empty() && !present {
        return;
    }
    // A language whose content is empty is not published: no
    // `Templates/*/Ext/Template.xml` of ERP WE 2.5, БСП 3.1 or
    // Документооборот 3.0 as the platform dumps them carries an empty
    // `<v8:content>`, and ERP WE `Documents/СверкаВзаиморасчетов/Templates/
    // ПФ_MXL_АктСверкиВзаимныхРасчетов` stores `{"ru",""}` for a format the
    // platform writes as `<format/>`.
    let values = values
        .iter()
        .filter(|value| !value.content.is_empty())
        .collect::<Vec<_>>();
    if values.is_empty() {
        _ = write!(xml, "\t\t<{tag}/>\r\n");
        return;
    }
    _ = write!(xml, "\t\t<{tag}>\r\n");
    for value in values {
        xml.push_str("\t\t\t<v8:item>\r\n");
        _ = write!(
            xml,
            "\t\t\t\t<v8:lang>{}</v8:lang>\r\n",
            XmlElementText(&value.lang)
        );
        _ = write!(
            xml,
            "\t\t\t\t<v8:content>{}</v8:content>\r\n",
            XmlElementText(&value.content)
        );
        xml.push_str("\t\t\t</v8:item>\r\n");
    }
    _ = write!(xml, "\t\t</{tag}>\r\n");
}

pub fn moxel_format_for_index(spreadsheet: &MoxelSpreadsheet, format_index: usize) -> MoxelFormat {
    // Where the pool is the platform's own first-reference walk every site
    // already carries an internal slot, so the split's own length is the
    // boundary between the two halves. Re-deriving it from the column
    // references would read a remapped slot as a slot count.
    let column_format_slots = if spreadsheet.first_use_pool.is_some() {
        spreadsheet.column_formats.len()
    } else {
        spreadsheet
            .column_formats
            .len()
            .max(moxel_column_format_slots(
                &spreadsheet.column_sets,
                spreadsheet.column_count,
            ))
    };
    if let Some(format) = spreadsheet
        .column_formats
        .get(format_index.saturating_sub(1))
        .cloned()
    {
        return format;
    }
    if let Some(format) = spreadsheet.extra_formats.get(&format_index).cloned() {
        return format;
    }
    // A slot inside the table renders from the table. Only the slot past its end
    // - the one the default format is materialized into - is rendered from the
    // default format itself.
    if spreadsheet.default_format_index == Some(format_index)
        && format_index
            > column_format_slots.max(spreadsheet.column_formats.len()) + spreadsheet.formats.len()
    {
        if spreadsheet.column_sets.len() == 1
            && spreadsheet.header_footer_format_index == Some(format_index)
            && format_index > column_format_slots
            && let Some(format) = spreadsheet
                .formats
                .get(format_index - column_format_slots - 1)
                .cloned()
        {
            return format;
        }
        // The slot `<defaultFormatIndex>` materializes carries the leading
        // default-format record's own bytes wherever the body states one. The
        // reader already reads that record for the index itself -- a table
        // entry equal to it repoints the index onto that entry rather than
        // growing a copy beside it -- so the slot the index does land on is
        // that same record.
        //
        // Evidence (ERP УХ 3.2.12.6, `Documents/ОперацияМеждународный/
        // Templates/МакетЗагрузкиПроводокБезКорреспонденции` and
        // `…СКорреспонденцией`): both bodies state a leading record --
        // `{190,0,0,0,0,0,72}` and its five-member sibling -- that no entry of
        // their 22- and 25-entry tables carries, and native publishes exactly
        // 23 and 26 `<format>` elements whose last one is that record, named by
        // `<defaultFormatIndex>` 23 and 26. Rendering the slot from the
        // `{1,0,<style>}` border-colour record plus the scanned default width
        // instead put different bytes there, which left the leading record
        // unfound in the pool and appended it as one more entry - the two
        // documents' only difference from native.
        if let Some(leading) = spreadsheet
            .leading_default_format
            .as_ref()
            .filter(|format| !format.is_empty())
        {
            return leading.clone();
        }
        let mut format = spreadsheet.default_format.clone();
        if format.width.is_none() {
            format.width = spreadsheet.default_format_width;
            if format.font.is_none() {
                format.font = spreadsheet.default_format_font;
            }
        }
        if !format.is_empty() {
            return format;
        }
        return MoxelFormat {
            width: spreadsheet.default_format_width,
            ..MoxelFormat::default()
        };
    }
    if format_index <= column_format_slots {
        return MoxelFormat::default();
    }
    spreadsheet
        .formats
        .get(format_index - column_format_slots - 1)
        .cloned()
        .unwrap_or_default()
}

pub fn push_moxel_format_usize(xml: &mut String, tag: &str, value: Option<usize>) {
    if let Some(value) = value {
        _ = write!(xml, "\t\t<{tag}>{value}</{tag}>\r\n");
    }
}

pub fn push_moxel_format_i32(xml: &mut String, tag: &str, value: Option<i32>) {
    if let Some(value) = value {
        _ = write!(xml, "\t\t<{tag}>{value}</{tag}>\r\n");
    }
}

pub fn push_moxel_format_bool(xml: &mut String, tag: &str, value: Option<bool>) {
    if let Some(value) = value {
        _ = write!(xml, "\t\t<{tag}>{}</{tag}>\r\n", xml_bool(value));
    }
}

pub fn push_moxel_format_text(xml: &mut String, tag: &str, value: Option<&str>) {
    if let Some(value) = value {
        _ = write!(xml, "\t\t<{tag}>{}</{tag}>\r\n", XmlElementText(value));
    }
}

pub fn push_moxel_format_color(xml: &mut String, tag: &str, value: Option<&str>) {
    if let Some(name) = value.and_then(|value| value.strip_prefix("windows:")) {
        _ = write!(
            xml,
            "\t\t<{tag} xmlns:d3p1=\"http://v8.1c.ru/8.1/data/ui/colors/windows\">d3p1:{}</{tag}>\r\n",
            XmlElementText(name)
        );
    } else if let Some(value) = value.filter(|value| value.starts_with("d3p1:")) {
        _ = write!(
            xml,
            "\t\t<{tag} xmlns:d3p1=\"http://v8.1c.ru/8.1/data/ui/colors/web\">{}</{tag}>\r\n",
            XmlElementText(value)
        );
    } else if let Some(name) = value.and_then(|value| value.strip_prefix("pal:")) {
        // A revision-four palette slot now reads back as `pal:<name>`, and the
        // compiler resolves it through the namespace declared here.
        _ = write!(
            xml,
            "\t\t<{tag} xmlns:pal=\"{PALETTE_COLORS_NS}\">pal:{}</{tag}>\r\n",
            XmlElementText(name)
        );
    } else {
        push_moxel_format_text(xml, tag, value);
    }
}

pub fn push_moxel_picture_xml(xml: &mut String, picture: &MoxelPicture) {
    xml.push_str("\t<picture>\r\n");
    _ = write!(xml, "\t\t<index>{}</index>\r\n", picture.index);
    // The record's seventh member decides the attribute: 0 writes `t="false"`,
    // anything else writes no `t` at all. Evidence (native 1С:УТ 11.5.27.75):
    // of the 363 picture elements in the tree that carry a body or a reference,
    // 362 write `t="false"` and one - `ПроверкаКонтрагента/.../ФакторыРиска` -
    // writes none, and that one is the only record whose seventh member is not
    // 0.
    let transparency = if picture.transparency == 0 {
        " t=\"false\"".to_owned()
    } else {
        String::new()
    };
    // The transparent pixel's own coordinates, published beside (never with)
    // the flag -- see `MoxelPicture::transparent_pixel`.
    let transparency = match picture.transparent_pixel {
        Some((x, y)) => format!("{transparency} tx=\"{x}\" ty=\"{y}\""),
        None => transparency,
    };
    if let Some(payload) = &picture.payload {
        _ = write!(
            xml,
            "\t\t<picture{transparency}>{}</picture>\r\n",
            XmlText(payload)
        );
    } else if let Some(ref_name) = &picture.ref_name {
        _ = write!(
            xml,
            "\t\t<picture{transparency} ref=\"{}\"/>\r\n",
            XmlText(ref_name)
        );
    } else {
        xml.push_str("\t\t<picture/>\r\n");
    }
    xml.push_str("\t</picture>\r\n");
}

pub fn push_moxel_drawing_xml(
    xml: &mut String,
    drawing: &MoxelDrawing,
    output_format_index_map: &BTreeMap<usize, usize>,
) {
    push_moxel_drawing_xml_with_policy(
        xml,
        drawing,
        output_format_index_map,
        MoxelChartSeriesAutomaticName::Stored,
    );
}

fn push_moxel_drawing_xml_with_policy(
    xml: &mut String,
    drawing: &MoxelDrawing,
    output_format_index_map: &BTreeMap<usize, usize>,
    policy: MoxelChartSeriesAutomaticName,
) {
    xml.push_str("\t<drawing>\r\n");
    let drawing_type = match drawing.kind {
        MoxelDrawingKind::Shape(shape) => shape,
        MoxelDrawingKind::Object => "Object",
        MoxelDrawingKind::Picture { .. } => "Picture",
        MoxelDrawingKind::Chart(_) => "Chart",
        MoxelDrawingKind::GanttChart(_) => "GanttChart",
    };
    _ = write!(xml, "\t\t<drawingType>{drawing_type}</drawingType>\r\n");
    _ = write!(xml, "\t\t<id>{}</id>\r\n", drawing.id);
    let format_index = output_format_index_map
        .get(&drawing.format_index)
        .copied()
        .unwrap_or(drawing.format_index);
    _ = write!(xml, "\t\t<formatIndex>{}</formatIndex>\r\n", format_index);
    // Member publication order is `text`/`parameter`, `value`,
    // `detailParameter`, which is the reverse of their slot order in the record;
    // the 9 records that carry all three pin it.
    if drawing.members.text_present && drawing.members.text.is_empty() {
        // The member is declared and carries no language -- see
        // `MoxelDrawingMembers::text_present`.
        xml.push_str("\t\t<text/>\r\n");
    } else if !drawing.members.text.is_empty() {
        xml.push_str("\t\t<text>\r\n");
        for item in &drawing.members.text {
            xml.push_str("\t\t\t<v8:item>\r\n");
            _ = write!(
                xml,
                "\t\t\t\t<v8:lang>{}</v8:lang>\r\n",
                XmlElementText(&item.lang)
            );
            _ = write!(
                xml,
                "\t\t\t\t<v8:content>{}</v8:content>\r\n",
                XmlElementText(&item.content)
            );
            xml.push_str("\t\t\t</v8:item>\r\n");
        }
        xml.push_str("\t\t</text>\r\n");
    }
    if let Some(parameter) = &drawing.members.parameter {
        _ = write!(
            xml,
            "\t\t<parameter>{}</parameter>\r\n",
            XmlElementText(parameter)
        );
    }
    if let Some(value) = &drawing.members.value {
        if value.is_empty() {
            xml.push_str("\t\t<value xsi:type=\"xs:string\"/>\r\n");
        } else {
            _ = write!(
                xml,
                "\t\t<value xsi:type=\"xs:string\">{}</value>\r\n",
                XmlElementText(value)
            );
        }
    }
    // An empty detail parameter is not written: no native tree of the stand
    // spells `<detailParameter>` empty, and the drawings of older spreadsheets
    // (root revisions 8/9) that store an empty one are written without it
    // (4 in a real configuration).
    if let Some(detail_parameter) = drawing
        .members
        .detail_parameter
        .as_ref()
        .filter(|parameter| !parameter.is_empty())
    {
        _ = write!(
            xml,
            "\t\t<detailParameter>{}</detailParameter>\r\n",
            XmlElementText(detail_parameter)
        );
    }
    _ = write!(xml, "\t\t<beginRow>{}</beginRow>\r\n", drawing.begin_row);
    _ = write!(
        xml,
        "\t\t<beginRowOffset>{}</beginRowOffset>\r\n",
        drawing.begin_row_offset
    );
    _ = write!(xml, "\t\t<endRow>{}</endRow>\r\n", drawing.end_row);
    _ = write!(
        xml,
        "\t\t<endRowOffset>{}</endRowOffset>\r\n",
        drawing.end_row_offset
    );
    _ = write!(
        xml,
        "\t\t<beginColumn>{}</beginColumn>\r\n",
        drawing.begin_column
    );
    _ = write!(
        xml,
        "\t\t<beginColumnOffset>{}</beginColumnOffset>\r\n",
        drawing.begin_column_offset
    );
    _ = write!(xml, "\t\t<endColumn>{}</endColumn>\r\n", drawing.end_column);
    _ = write!(
        xml,
        "\t\t<endColumnOffset>{}</endColumnOffset>\r\n",
        drawing.end_column_offset
    );
    _ = write!(
        xml,
        "\t\t<autoSize>{}</autoSize>\r\n",
        xml_bool(drawing.auto_size)
    );
    let picture_size = match &drawing.kind {
        MoxelDrawingKind::Picture { picture_size, .. } => *picture_size,
        MoxelDrawingKind::Shape(_)
        | MoxelDrawingKind::Object
        | MoxelDrawingKind::Chart(_)
        | MoxelDrawingKind::GanttChart(_) => "Stretch",
    };
    _ = write!(xml, "\t\t<pictureSize>{picture_size}</pictureSize>\r\n");
    _ = write!(xml, "\t\t<zOrder>{}</zOrder>\r\n", drawing.z_order);
    match &drawing.kind {
        MoxelDrawingKind::Shape(_) | MoxelDrawingKind::Object => {}
        MoxelDrawingKind::Picture { picture_index, .. } => {
            _ = write!(xml, "\t\t<pictureIndex>{picture_index}</pictureIndex>\r\n");
        }
        MoxelDrawingKind::Chart(chart) => {
            push_moxel_chart_xml_with_automatic_name(xml, chart, policy)
        }
        MoxelDrawingKind::GanttChart(gantt) => {
            push_moxel_gantt_chart_xml_with_policy(xml, gantt, policy)
        }
    }
    xml.push_str("\t</drawing>\r\n");
}

fn push_moxel_chart_xml(xml: &mut String, chart: &MoxelChart) {
    push_moxel_chart_xml_with_automatic_name(xml, chart, MoxelChartSeriesAutomaticName::host());
}

fn push_moxel_chart_xml_with_automatic_name(
    xml: &mut String,
    chart: &MoxelChart,
    automatic_name: MoxelChartSeriesAutomaticName,
) {
    xml.push_str(
        "\t\t<object xmlns:d3p1=\"http://v8.1c.ru/8.2/data/chart\" xsi:type=\"d3p1:Chart\">\r\n",
    );
    push_moxel_chart_text(xml, "seriesCurId", chart.series_cur_id);
    push_moxel_chart_text(xml, "pointsCurId", chart.points_cur_id);
    push_moxel_chart_bool(xml, "isSeriesDesign", chart.is_series_design);
    // Preserve the real-series eligibility contract. The mandatory extra
    // series has its own generated name even with zero real series or Palette8;
    // explicit publication selects its representation independently of these.
    let automatic_names_apply = !chart.has_extended_scales && !chart.real_series.is_empty();
    push_moxel_chart_text(xml, "realSeriesCount", chart.real_series.len());
    for series in &chart.real_series {
        push_moxel_chart_series_xml(
            xml,
            "realSeriesData",
            series,
            automatic_names_apply,
            automatic_name,
        );
    }
    push_moxel_chart_series_xml(
        xml,
        "realExSeriesData",
        &chart.real_extra_series,
        automatic_names_apply || automatic_name != MoxelChartSeriesAutomaticName::Stored,
        automatic_name,
    );
    push_moxel_chart_bool(xml, "isPointsDesign", chart.is_points_design);
    push_moxel_chart_text(xml, "realPointCount", chart.real_points.len());
    for point in &chart.real_points {
        push_moxel_chart_point_xml(xml, point);
    }
    push_moxel_chart_text(xml, "curSeries", chart.cur_series);
    push_moxel_chart_text(xml, "curPoint", chart.cur_point);
    push_moxel_chart_literal(xml, "chartType", chart.chart_type);
    push_moxel_chart_literal(xml, "circleLabelType", "None");
    push_moxel_chart_literal(xml, "labelsDelimiter", ", ");
    push_moxel_chart_literal(xml, "labelsLocation", chart.labels_location);
    push_moxel_chart_empty(xml, "lbFormat");
    push_moxel_chart_empty(xml, "lbpFormat");
    push_moxel_chart_literal(xml, "labelsColor", &chart.front_colors[0]);
    xml.push_str("\t\t\t<d3p1:labelsFont kind=\"AutoFont\"/>\r\n");
    push_moxel_chart_bool(xml, "transparentLabelsBkg", true);
    push_moxel_chart_literal(xml, "labelsBkgColor", "auto");
    push_moxel_chart_border_xml(xml, "labelsBorder", 1, "Single");
    push_moxel_chart_literal(xml, "labelsBorderColor", "auto");
    push_moxel_chart_literal(xml, "circleExpandMode", "None");
    push_moxel_chart_literal(xml, "chart3Dcrd", "SouthWest");
    push_moxel_chart_localized_xml(xml, "title", &chart.title, 3);
    push_moxel_chart_bool(xml, "isShowTitle", chart.is_show_title);
    push_moxel_chart_bool(xml, "isShowLegend", chart.is_show_legend);
    push_moxel_chart_border_xml(
        xml,
        "ttlBorder",
        chart.ttl_border.width,
        chart.ttl_border.style,
    );
    push_moxel_chart_literal(xml, "ttlBorderColor", &chart.ttl_border_color);
    push_moxel_chart_border_xml(
        xml,
        "lgBorder",
        chart.lg_border.width,
        chart.lg_border.style,
    );
    push_moxel_chart_literal(xml, "lgBorderColor", &chart.lg_border_color);
    push_moxel_chart_border_xml(
        xml,
        "chBorder",
        chart.ch_border.width,
        chart.ch_border.style,
    );
    push_moxel_chart_literal(xml, "chBorderColor", &chart.ch_border_color);
    push_moxel_chart_bool(xml, "transparent", chart.transparent);
    push_moxel_chart_literal(xml, "bkgColor", &chart.front_colors[1]);
    push_moxel_chart_bool(xml, "isTrnspTtl", chart.transparent_title);
    push_moxel_chart_literal(xml, "ttlColor", &chart.front_colors[2]);
    push_moxel_chart_bool(xml, "isTrnspLeg", chart.transparent_legend);
    push_moxel_chart_literal(xml, "legColor", &chart.front_colors[3]);
    push_moxel_chart_bool(xml, "isTrnspCh", false);
    push_moxel_chart_literal(xml, "chColor", &chart.front_colors[4]);
    push_moxel_chart_literal(xml, "ttlTxtColor", &chart.front_colors[5]);
    push_moxel_chart_literal(xml, "legTxtColor", &chart.front_colors[6]);
    push_moxel_chart_literal(xml, "chTxtColor", &chart.front_colors[7]);
    push_moxel_chart_font_xml(xml, "ttlFont", &chart.ttl_font);
    push_moxel_chart_font_xml(xml, "legFont", &chart.leg_font);
    push_moxel_chart_font_xml(xml, "chFont", &chart.ch_font);
    // The five scale flags were five literal `true`s asserted on
    // `tail[34..39)`. They are the same five slots the form chart's own
    // writer reads as `isShowScale`, `isShowScaleVL`, `isShowSeriesScale`,
    // `isShowPointsScale` and `isShowValuesScale`, and seed
    // `chartA-wf-vsgrid` -- `МакетФакторныйАнализВодопад` with only
    // `<d3p1:gridLinesShowMode>` changed to `DontShow` -- moves `tail[35]`
    // from `"1"` to `"0"` and publishes
    // `<d3p1:isShowScaleVL>false</d3p1:isShowScaleVL>` along with it. All 58
    // chart records of the stand store `"1"` in all five, so the literals
    // were right for the corpus and wrong for the platform.
    for (tag, flag) in [
        ("isShowScale", chart.is_show_scale),
        ("isShowScaleVL", chart.is_show_scale_vl),
        ("isShowSeriesScale", chart.is_show_series_scale),
        ("isShowPointsScale", chart.is_show_points_scale),
        ("isShowValuesScale", chart.is_show_values_scale),
    ] {
        push_moxel_chart_bool(xml, tag, flag);
    }
    push_moxel_chart_localized_xml(xml, "vsFormat", &chart.values_scale_format, 3);
    // `xLabelsOrientation` reads `post[1]`'s own code, cross-checked against
    // `pointsScale`'s orientation member, which mirrors it. `Auto` is the
    // code `"2"`, not "the record has no extended scales".
    push_moxel_chart_literal(
        xml,
        "xLabelsOrientation",
        chart.x_labels_orientation.unwrap_or("Auto"),
    );
    push_moxel_chart_line_xml(xml, "scaleLine", &MoxelChartLine { width: 1 }, 3, "Solid");
    push_moxel_chart_literal(xml, "scaleColor", &chart.scale_color);
    push_moxel_chart_bool(xml, "isAutoSeriesName", chart.is_auto_series_name);
    push_moxel_chart_bool(xml, "isAutoPointName", chart.is_auto_point_name);
    push_moxel_chart_literal(xml, "maxMode", "NotDefined");
    push_moxel_chart_text(xml, "maxSeries", chart.max_series);
    push_moxel_chart_text(xml, "maxSeriesPrc", 30);
    push_moxel_chart_literal(xml, "spaceMode", "Half");
    push_moxel_chart_text(xml, "baseVal", chart.base_val);
    push_moxel_chart_bool(xml, "isOutline", chart.is_outline);
    push_moxel_chart_text(xml, "realPiePoint", 0);
    push_moxel_chart_text(xml, "realStockSeries", 0);
    push_moxel_chart_bool(xml, "isLight", true);
    push_moxel_chart_bool(xml, "isGradient", false);
    push_moxel_chart_bool(xml, "isTransposition", false);
    push_moxel_chart_bool(xml, "hideBaseVal", false);
    push_moxel_chart_bool(xml, "dataTable", false);
    push_moxel_chart_bool(xml, "dtVerLines", true);
    push_moxel_chart_bool(xml, "dtHorLines", true);
    push_moxel_chart_literal(xml, "dtHAlign", "Right");
    push_moxel_chart_empty(xml, "dtFormat");
    push_moxel_chart_bool(xml, "dtKeys", true);
    // `paletteKind` is the document palette's own name, read from
    // `post[rectangle_start + 16]`'s code (`14` = none named, published
    // `Auto`) and cross-checked against `post[0]`, which mirrors it. The
    // same name is published a second time inside
    // `colorPaletteDescription` below.
    push_moxel_chart_literal(
        xml,
        "paletteKind",
        chart.color_palette.name.unwrap_or("Auto"),
    );
    push_moxel_chart_literal(
        xml,
        "animation",
        if chart.animation_auto {
            "Auto"
        } else {
            "DontUse"
        },
    );
    push_moxel_chart_text(xml, "rebuildTime", chart.rebuild_time);
    push_moxel_chart_bool(xml, "isTransposed", false);
    push_moxel_chart_bool(xml, "autoTransposition", false);
    push_moxel_chart_bool(xml, "legendScrollEnable", chart.legend_scroll_enable);
    push_moxel_chart_literal(xml, "surfaceColor", "#A90000");
    push_moxel_chart_literal(xml, "radarScaleType", "Circle");
    push_moxel_chart_literal(xml, "gaugeValuesPresentation", "Needle");
    push_moxel_chart_gauge_bands_xml(xml, &chart.gauge_bands);
    push_moxel_chart_text(xml, "beginGaugeAngle", 0);
    push_moxel_chart_text(xml, "endGaugeAngle", 180);
    push_moxel_chart_text(xml, "gaugeThickness", chart.gauge_thickness);
    push_moxel_chart_literal(xml, "gaugeLabelsLocation", "InsideScale");
    push_moxel_chart_bool(xml, "gaugeLabelsArcDirection", false);
    push_moxel_chart_text(xml, "gaugeBushThickness", chart.gauge_bush_thickness);
    push_moxel_chart_literal(xml, "gaugeBushColor", "#A9A9A9");
    push_moxel_chart_bool(xml, "autoMaxValue", chart.auto_max_value);
    push_moxel_chart_literal(xml, "userMaxValue", &chart.user_max_value);
    push_moxel_chart_bool(xml, "autoMinValue", chart.auto_min_value);
    push_moxel_chart_literal(xml, "userMinValue", &chart.user_min_value);
    push_moxel_chart_bool(xml, "elementsIsInit", chart.elements_is_init);
    // `post[7..10)` in `validate_moxel_chart_v74_post_prefix`, read as
    // `is_title_init`: proven independent of `isShowLegend`/
    // `legendPlacement` and of `has_extended_scales` by two separate seed
    // pairs that each toggle only one of those and leave this trio's raw
    // slots unchanged. No record observed varies the three flags from each
    // other, so this writer does not either.
    push_moxel_chart_bool(xml, "titleIsInit", chart.is_title_init);
    push_moxel_chart_bool(xml, "legendIsInit", chart.is_title_init);
    push_moxel_chart_bool(xml, "chartIsInit", chart.is_title_init);
    push_moxel_chart_rectangle_xml(xml, "elementsChart", &chart.elements_chart);
    push_moxel_chart_rectangle_xml(xml, "elementsLegend", &chart.elements_legend);
    push_moxel_chart_rectangle_xml(xml, "elementsTitle", &chart.elements_title);
    push_moxel_chart_literal(xml, "borderColor", &chart.border_color);
    push_moxel_chart_border_xml(xml, "border", chart.border.width, chart.border.style);
    push_moxel_chart_empty(xml, "dataSourceDescription");
    push_moxel_chart_bool(xml, "isDataSourceMode", false);
    push_moxel_chart_bool(xml, "isRandomizedNewValues", chart.is_randomized_new_values);
    push_moxel_chart_data_items_xml(xml, &chart.real_data_items);
    push_moxel_chart_text(xml, "splineStrain", chart.spline_strain);
    push_moxel_chart_literal(xml, "translucencePercent", &chart.translucence_percent);
    push_moxel_chart_literal(
        xml,
        "funnelNeckHeightPercent",
        &chart.funnel_neck_height_percent,
    );
    push_moxel_chart_literal(
        xml,
        "funnelNeckWidthPercent",
        &chart.funnel_neck_width_percent,
    );
    push_moxel_chart_literal(xml, "funnelGapSumPercent", &chart.funnel_gap_sum_percent);
    push_moxel_chart_line_xml(
        xml,
        "multiStageLinkLine",
        &MoxelChartLine { width: 1 },
        3,
        "Solid",
    );
    push_moxel_chart_literal(xml, "multiStageLinkColor", "#000000");
    push_moxel_chart_axis_xml(xml, "valuesAxis", &chart.values_axis);
    push_moxel_chart_axis_xml(xml, "pointsAxis", &chart.points_axis);
    push_moxel_chart_scale_xml(xml, "pointsScale", &chart.points_scale);
    // `valuesScale` used to be reconstructed from three flags outside the
    // record -- non-empty `vsFormat`, `has_extended_scales`, and
    // `isShowTitle && elementsIsInit`. It has its own record, at
    // `axes_position + 13`, and every child reads its own member of it. The
    // three-flag rule happened to fit the 58 records because each flag
    // tracked one of those members; it could not spell
    // `МакетФакторныйАнализВодопад`'s grid line or label font at all.
    push_moxel_chart_scale_xml(xml, "valuesScale", &chart.values_scale);
    for (tag, placement) in [
        ("legendPlacement", chart.legend_placement),
        ("plotAreaPlacement", chart.plot_placement),
        ("titleAreaPlacement", chart.title_placement),
    ] {
        if let Some(value) = placement {
            push_moxel_chart_literal(xml, tag, value);
        }
    }
    push_moxel_chart_palette_xml(xml, "colorPaletteDescription", &chart.color_palette);
    push_moxel_chart_palette_xml(
        xml,
        "referenceBandsColorPaletteDescription",
        &chart.reference_bands_palette,
    );
    xml.push_str("\t\t</object>\r\n");
}

/// A chart drawing's stored object -- member 12 of its record -- as the
/// `<object>` element the exporter publishes for it, or `None` where the
/// reader refuses the record. The template writer checks the charts it
/// builds against this.
pub fn render_moxel_chart_object_xml(
    field: &str,
    gantt: bool,
    object_refs: &BTreeMap<String, String>,
) -> Option<String> {
    render_moxel_chart_object_for_layout(field, gantt, object_refs, false)
}

pub fn render_moxel_chart_object_for_layout(
    field: &str,
    gantt: bool,
    object_refs: &BTreeMap<String, String>,
    xml_2_22: bool,
) -> Option<String> {
    let mut xml = String::new();
    if gantt {
        let wrapped = split_1c_braced_fields(field, 0)?;
        if wrapped.len() != 1 {
            return None;
        }
        let mut chart = parse_moxel_gantt_chart(wrapped.first()?, object_refs)?;
        chart.xml_2_22 = xml_2_22;
        push_moxel_gantt_chart_xml(&mut xml, &chart);
    } else {
        let chart = parse_moxel_chart(field, object_refs)?;
        push_moxel_chart_xml(&mut xml, &chart);
    }
    Some(xml)
}

/// Re-wraps `push_moxel_chart_xml`'s `<object xsi:type="d3p1:Chart">`
/// fragment (two-tab indent, itself a `<drawing>` element's direct child) as
/// the three-tab-indented `<d3p1:chart>` a `GanttChart` object nests it
/// under instead -- same content, different wrapper tag and one extra tab
/// throughout. Written this way rather than a second copy of
/// `push_moxel_chart_xml` because the two are otherwise byte-for-byte
/// identical: native UT 11.5.27.75's two `GanttChart` templates' own
/// `<d3p1:chart>` blocks decode through the exact same `parse_moxel_chart`.
fn push_moxel_gantt_embedded_chart_xml(
    xml: &mut String,
    chart: &MoxelChart,
    policy: MoxelChartSeriesAutomaticName,
) {
    let mut inner = String::new();
    push_moxel_chart_xml_with_automatic_name(&mut inner, chart, policy);
    let mut lines: Vec<&str> = inner.split("\r\n").collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    let last_index = lines.len().saturating_sub(1);
    for (index, line) in lines.iter().enumerate() {
        if index == 0 {
            xml.push_str("\t\t\t<d3p1:chart>\r\n");
        } else if index == last_index {
            xml.push_str("\t\t\t</d3p1:chart>\r\n");
        } else {
            xml.push('\t');
            xml.push_str(line);
            xml.push_str("\r\n");
        }
    }
}

/// `<object xsi:type="d3p1:GanttChart">`'s own content, past the shared
/// `<d3p1:chart>` block `push_moxel_gantt_embedded_chart_xml` writes. See
/// `MoxelGanttChart`'s doc comment for which of these fields are real and
/// which are literals no observation (either of the corpus's two records)
/// varies.
fn push_moxel_gantt_chart_xml(xml: &mut String, gantt: &MoxelGanttChart) {
    push_moxel_gantt_chart_xml_with_policy(xml, gantt, MoxelChartSeriesAutomaticName::Stored);
}

fn push_moxel_gantt_chart_xml_with_policy(
    xml: &mut String,
    gantt: &MoxelGanttChart,
    policy: MoxelChartSeriesAutomaticName,
) {
    xml.push_str(
        "\t\t<object xmlns:d3p1=\"http://v8.1c.ru/8.2/data/chart\" xsi:type=\"d3p1:GanttChart\">\r\n",
    );
    push_moxel_gantt_embedded_chart_xml(xml, &gantt.chart, policy);

    xml.push_str("\t\t\t<d3p1:points>\r\n");
    push_moxel_chart_bool_indented(xml, "testMode", false, 4);
    xml.push_str("\t\t\t\t<d3p1:value>\r\n");
    for tag in [
        "itemKey",
        "key",
        "parentKey",
        "leftKey",
        "rightKey",
        "extKey",
    ] {
        push_moxel_chart_text_indented(xml, tag, 0, 5);
    }
    xml.push_str("\t\t\t\t\t<d3p1:title/>\r\n");
    push_moxel_chart_text_indented(xml, "cacheKey", 0, 5);
    push_moxel_chart_literal_indented(xml, "baseData", &gantt.points_base_data, 5);
    xml.push_str("\t\t\t\t\t<d3p1:font kind=\"AutoFont\"/>\r\n");
    xml.push_str("\t\t\t\t\t<d3p1:picture/>\r\n");
    xml.push_str("\t\t\t\t</d3p1:value>\r\n");
    xml.push_str("\t\t\t\t<d3p1:contentCacheItem>\r\n");
    push_moxel_chart_literal_indented(xml, "mainColor", "#000000", 5);
    push_moxel_chart_literal_indented(xml, "secondColor", "#000000", 5);
    push_moxel_chart_literal_indented(xml, "backColor", "auto", 5);
    push_moxel_chart_literal_indented(xml, "textColor", "auto", 5);
    xml.push_str("\t\t\t\t</d3p1:contentCacheItem>\r\n");
    push_moxel_chart_bool_indented(xml, "autoText", gantt.points_auto_text, 4);
    push_moxel_chart_bool_indented(xml, "useValuesReverseBehavior", false, 4);
    xml.push_str("\t\t\t</d3p1:points>\r\n");

    xml.push_str("\t\t\t<d3p1:series>\r\n");
    push_moxel_chart_bool_indented(xml, "testMode", false, 4);
    xml.push_str("\t\t\t\t<d3p1:value>\r\n");
    for tag in [
        "itemKey",
        "key",
        "parentKey",
        "leftKey",
        "rightKey",
        "extKey",
    ] {
        push_moxel_chart_text_indented(xml, tag, 0, 5);
    }
    xml.push_str("\t\t\t\t\t<d3p1:title/>\r\n");
    push_moxel_chart_text_indented(xml, "cacheKey", 0, 5);
    push_moxel_chart_literal_indented(xml, "baseData", &gantt.series_base_data, 5);
    xml.push_str("\t\t\t\t</d3p1:value>\r\n");
    xml.push_str("\t\t\t\t<d3p1:contentCacheItem>\r\n");
    push_moxel_chart_literal_indented(xml, "mainColor", "#000000", 5);
    push_moxel_chart_literal_indented(xml, "secondColor", "#000000", 5);
    push_moxel_chart_literal_indented(xml, "hatchBetweenIntervalsColor", "#000000", 5);
    xml.push_str("\t\t\t\t</d3p1:contentCacheItem>\r\n");
    push_moxel_chart_bool_indented(xml, "autoText", gantt.series_auto_text, 4);
    push_moxel_chart_bool_indented(xml, "useValuesReverseBehavior", false, 4);
    xml.push_str("\t\t\t</d3p1:series>\r\n");

    push_moxel_chart_bool_indented(xml, "drawEmpty", gantt.draw_empty, 3);

    xml.push_str("\t\t\t<d3p1:timeScale>\r\n");
    push_moxel_chart_literal_indented(xml, "placement", "Top", 4);
    for level in &gantt.time_scale.levels {
        xml.push_str("\t\t\t\t<d3p1:level>\r\n");
        push_moxel_chart_literal_indented(xml, "measure", level.measure, 5);
        push_moxel_chart_text_indented(xml, "interval", 1, 5);
        push_moxel_chart_bool_indented(xml, "show", level.show, 5);
        push_moxel_chart_line_xml(
            xml,
            "line",
            &MoxelChartLine { width: 1 },
            5,
            level.line_style,
        );
        push_moxel_chart_literal_indented(xml, "scaleColor", "#C0C0C0", 5);
        push_moxel_chart_literal_indented(xml, "dayFormatRule", level.day_format_rule, 5);
        push_moxel_chart_localized_xml(xml, "format", &level.format, 5);
        xml.push_str("\t\t\t\t\t<d3p1:labels>\r\n");
        push_moxel_chart_text_indented(xml, "ticks", 0, 6);
        xml.push_str("\t\t\t\t\t</d3p1:labels>\r\n");
        push_moxel_chart_literal_indented(xml, "backColor", "auto", 5);
        push_moxel_chart_literal_indented(xml, "textColor", "auto", 5);
        push_moxel_chart_bool_indented(xml, "showPereodicalLabels", true, 5);
        xml.push_str("\t\t\t\t</d3p1:level>\r\n");
    }
    push_moxel_chart_bool_indented(xml, "transparent", false, 4);
    push_moxel_chart_literal_indented(xml, "backColor", &gantt.time_scale.back_color, 4);
    push_moxel_chart_literal_indented(xml, "textColor", "style:FormTextColor", 4);
    push_moxel_chart_text_indented(xml, "currentLevel", gantt.time_scale.current_level, 4);
    xml.push_str("\t\t\t</d3p1:timeScale>\r\n");

    push_moxel_chart_literal_indented(xml, "keepScaleVariant", gantt.keep_scale_variant, 3);
    push_moxel_chart_literal_indented(xml, "fixedVariantMeasure", gantt.fixed_variant_measure, 3);
    push_moxel_chart_text_indented(xml, "fixedVariantInterval", 1, 3);
    push_moxel_chart_bool_indented(xml, "autoFullInterval", gantt.auto_full_interval, 3);
    push_moxel_chart_literal_indented(xml, "fullIntervalBegin", &gantt.full_interval_begin, 3);
    push_moxel_chart_literal_indented(xml, "fullIntervalEnd", &gantt.full_interval_end, 3);
    push_moxel_chart_literal_indented(xml, "visualBegin", &gantt.visual_begin, 3);
    push_moxel_chart_literal_indented(xml, "intervalDrawType", gantt.interval_draw_type, 3);
    push_moxel_chart_text_indented(xml, "noneVariantChars", 3, 3);
    push_moxel_chart_literal_indented(xml, "noneVariantMeasure", "Day", 3);
    push_moxel_chart_literal_indented(xml, "verticalStretch", "None", 3);
    push_moxel_chart_bool_indented(xml, "verticalScrollEnable", gantt.vertical_scroll_enable, 3);
    push_moxel_chart_literal_indented(xml, "showValueText", "None", 3);
    xml.push_str("\t\t\t<d3p1:extTitle/>\r\n");
    push_moxel_chart_literal_indented(xml, "outboundColor", &gantt.outbound_color, 3);
    xml.push_str("\t\t\t<d3p1:backIntervals>\r\n");
    xml.push_str("\t\t\t\t<d3p1:collection>\r\n");
    push_moxel_chart_text_indented(xml, "ticks", 0, 5);
    xml.push_str("\t\t\t\t</d3p1:collection>\r\n");
    push_moxel_chart_text_indented(xml, "ticks", gantt.back_interval_ticks, 4);
    xml.push_str("\t\t\t</d3p1:backIntervals>\r\n");
    push_moxel_chart_literal_indented(xml, "linksColor", &gantt.links_color, 3);
    push_moxel_chart_line_xml(xml, "linksLine", &MoxelChartLine { width: 1 }, 3, "Solid");
    push_moxel_chart_literal_indented(xml, "showPointsText", gantt.show_points_text, 3);
    push_moxel_chart_literal_indented(xml, "showData", "Auto", 3);
    push_moxel_chart_literal_indented(xml, "textPlacement", gantt.tail.placement, 3);
    push_moxel_chart_literal_indented(xml, "intervalTextRepresentation", gantt.tail.text, 3);
    if gantt.xml_2_22 {
        push_moxel_chart_literal_indented(
            xml,
            ibcmd_schema::gantt::EDIT_STEP_ELEMENT,
            gantt.tail.step,
            3,
        );
    }

    xml.push_str("\t\t</object>\r\n");
}

/// Public English automatic-name representation over an unchanged cached name.
/// The localized item's language is retained; only its content is republished.
///
/// Native captures publish both this name and the stored cache. The public
/// source-owned CF in `ut-chart-policy/explicit-english-zero-series` was loaded
/// and exported by 8.3.27.2342 with `Pivot` at zero real series, disproving the
/// earlier universal positive-count claim. That name observation does not prove
/// a host, build, source-language or global target selector, nor full parity.
const MOXEL_CHART_AUTOMATIC_SERIES_NAME: &str = "Pivot";

/// An explicitly selected output representation, never an OS/build detector.
/// Stored remains the compatibility default and compiler source-roundtrip
/// representation. User-changed names and real-series eligibility are preserved.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub enum MoxelChartSeriesAutomaticName {
    /// Explicit English republication over an eligible unchanged name cache.
    RepublishedInEnglish,
    /// Explicit Russian republication; item language identifiers are preserved.
    Russian,
    /// Preserve the document's localized name cache.
    #[default]
    Stored,
}

impl MoxelChartSeriesAutomaticName {
    /// Compatibility default when no explicit projection was selected.
    ///
    /// A retained Windows 8.3.27.2214 capture published the stored cache on
    /// 36 series in 16 files, whereas earlier Windows captures published
    /// `Pivot`. The public source-owned 8.3.27.2342 Windows baseline also
    /// publishes `Pivot`, including an unchanged extra series at zero real
    /// series. Operating system alone therefore cannot select a projection.
    /// These observations do not isolate build, source script language,
    /// opaque language flags or load origin as the causal discriminator.
    ///
    /// Keep this default and compiler source validation Stored. The explicit
    /// English representation is available independently; selecting it for
    /// an export remains a separate, unresolved target-context decision.
    pub const fn host() -> Self {
        Self::Stored
    }
}

fn push_moxel_chart_series_text_xml(
    xml: &mut String,
    series: &MoxelChartSeries,
    automatic_names_apply: bool,
    automatic_name: MoxelChartSeriesAutomaticName,
) {
    push_moxel_chart_series_text_xml_with_host(xml, series, automatic_names_apply, automatic_name);
}

fn push_moxel_chart_series_text_xml_with_host(
    xml: &mut String,
    series: &MoxelChartSeries,
    automatic_names_apply: bool,
    automatic_name: MoxelChartSeriesAutomaticName,
) {
    if series.str_is_changed
        || !automatic_names_apply
        || automatic_name == MoxelChartSeriesAutomaticName::Stored
    {
        push_moxel_chart_localized_xml(xml, "text", &series.text, 4);
        return;
    }
    let automatic = series
        .text
        .iter()
        .map(|value| MoxelLocalizedValue {
            lang: value.lang.clone(),
            content: match automatic_name {
                MoxelChartSeriesAutomaticName::Russian => "Сводная",
                MoxelChartSeriesAutomaticName::RepublishedInEnglish => {
                    MOXEL_CHART_AUTOMATIC_SERIES_NAME
                }
                MoxelChartSeriesAutomaticName::Stored => {
                    unreachable!("stored names returned above")
                }
            }
            .to_string(),
        })
        .collect::<Vec<_>>();
    push_moxel_chart_localized_xml(xml, "text", &automatic, 4);
}

fn push_moxel_chart_series_xml(
    xml: &mut String,
    tag: &str,
    series: &MoxelChartSeries,
    automatic_names_apply: bool,
    automatic_name: MoxelChartSeriesAutomaticName,
) {
    _ = write!(xml, "\t\t\t<d3p1:{tag}>\r\n");
    push_moxel_chart_text_indented(xml, "id", series.id, 4);
    push_moxel_chart_literal_indented(xml, "color", &series.color, 4);
    push_moxel_chart_line_xml(xml, "line", &series.line, 4, "Solid");
    push_moxel_chart_literal_indented(xml, "marker", series.marker, 4);
    push_moxel_chart_series_text_xml(xml, series, automatic_names_apply, automatic_name);
    push_moxel_chart_bool_indented(xml, "strIsChanged", series.str_is_changed, 4);
    push_moxel_chart_bool_indented(xml, "isExpand", series.is_expand, 4);
    push_moxel_chart_bool_indented(xml, "isIndicator", series.is_indicator, 4);
    push_moxel_chart_bool_indented(xml, "colorPriority", series.color_priority, 4);
    _ = write!(xml, "\t\t\t</d3p1:{tag}>\r\n");
}

fn push_moxel_chart_point_xml(xml: &mut String, point: &MoxelChartPoint) {
    xml.push_str("\t\t\t<d3p1:realPointData>\r\n");
    push_moxel_chart_text_indented(xml, "id", point.id, 4);
    push_moxel_chart_literal_indented(xml, "color", &point.color, 4);
    push_moxel_chart_line_xml(xml, "line", &point.line, 4, "Solid");
    push_moxel_chart_literal_indented(xml, "marker", point.marker, 4);
    push_moxel_chart_localized_xml(xml, "text", &point.text, 4);
    push_moxel_chart_bool_indented(xml, "strIsChanged", point.str_is_changed, 4);
    push_moxel_chart_bool_indented(xml, "isExpand", point.is_expand, 4);
    push_moxel_chart_bool_indented(xml, "isIndicator", point.is_indicator, 4);
    push_moxel_chart_bool_indented(xml, "colorPriority", point.color_priority, 4);
    xml.push_str("\t\t\t</d3p1:realPointData>\r\n");
}

fn push_moxel_chart_line_xml(
    xml: &mut String,
    tag: &str,
    line: &MoxelChartLine,
    indent: usize,
    style: &str,
) {
    let tabs = "\t".repeat(indent);
    _ = write!(
        xml,
        "{tabs}<d3p1:{tag} width=\"{}\" gap=\"false\">\r\n",
        line.width
    );
    _ = write!(
        xml,
        "{tabs}\t<v8ui:style xsi:type=\"v8ui:ChartLineType\">{style}</v8ui:style>\r\n"
    );
    _ = write!(xml, "{tabs}</d3p1:{tag}>\r\n");
}

fn push_moxel_chart_border_xml(xml: &mut String, tag: &str, width: usize, style: &str) {
    _ = write!(xml, "\t\t\t<d3p1:{tag} width=\"{width}\">\r\n");
    _ = write!(
        xml,
        "\t\t\t\t<v8ui:style xsi:type=\"v8ui:ControlBorderType\">{style}</v8ui:style>\r\n"
    );
    _ = write!(xml, "\t\t\t</d3p1:{tag}>\r\n");
}

/// `ttlFont`/`legFont`/`chFont`: unlike the general `<font>` element
/// (`push_moxel_font_xml`), these are `d3p1:`-namespaced, three-tab-indented
/// and self-closing, so they get their own writer rather than sharing that
/// one's tag/indent literals.
fn push_moxel_chart_font_xml(xml: &mut String, tag: &str, font: &MoxelFont) {
    push_moxel_chart_font_xml_indented(xml, tag, font, 3);
}

fn push_moxel_chart_font_xml_indented(
    xml: &mut String,
    tag: &str,
    font: &MoxelFont,
    indent: usize,
) {
    _ = write!(xml, "{}<d3p1:{tag}", "\t".repeat(indent));
    if let Some(ref_name) = &font.ref_name {
        if ref_name.starts_with("sys:") {
            xml.push_str(" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\"");
        }
        _ = write!(xml, " ref=\"{}\"", XmlText(ref_name));
    }
    if let Some(face_name) = &font.face_name {
        _ = write!(xml, " faceName=\"{}\"", XmlText(face_name));
    }
    if let Some(height) = &font.height {
        _ = write!(xml, " height=\"{}\"", XmlText(height));
    }
    for (member, name) in [
        (font.bold, "bold"),
        (font.italic, "italic"),
        (font.underline, "underline"),
        (font.strikeout, "strikeout"),
    ] {
        if let Some(value) = member {
            _ = write!(xml, " {name}=\"{value}\"");
        }
    }
    _ = write!(xml, " kind=\"{}\"", font.kind);
    if let Some(scale) = font.scale {
        _ = write!(xml, " scale=\"{scale}\"");
    }
    xml.push_str("/>\r\n");
}

fn push_moxel_chart_localized_xml(
    xml: &mut String,
    tag: &str,
    values: &[MoxelLocalizedValue],
    indent: usize,
) {
    let tabs = "\t".repeat(indent);
    if values.is_empty() {
        _ = write!(xml, "{tabs}<d3p1:{tag}/>\r\n");
        return;
    }
    _ = write!(xml, "{tabs}<d3p1:{tag}>\r\n");
    for value in values {
        _ = write!(xml, "{tabs}\t<v8:item>\r\n");
        _ = write!(
            xml,
            "{tabs}\t\t<v8:lang>{}</v8:lang>\r\n",
            XmlElementText(&value.lang)
        );
        _ = write!(
            xml,
            "{tabs}\t\t<v8:content>{}</v8:content>\r\n",
            XmlElementText(&value.content)
        );
        _ = write!(xml, "{tabs}\t</v8:item>\r\n");
    }
    _ = write!(xml, "{tabs}</d3p1:{tag}>\r\n");
}

fn push_moxel_chart_gauge_bands_xml(xml: &mut String, bands: &[MoxelChartGaugeBand]) {
    // Evidence: the target record (no bands: `chartType == StackedBar`, not
    // `Gauge`) self-closes the element; every pre-existing corpus band
    // record (all `Gauge`) has at least one band and never exercised the
    // empty case.
    if bands.is_empty() {
        xml.push_str(
            "\t\t\t<d3p1:gaugeQualityBands useTextStr=\"false\" useTooltipStr=\"false\"/>\r\n",
        );
        return;
    }
    xml.push_str("\t\t\t<d3p1:gaugeQualityBands useTextStr=\"false\" useTooltipStr=\"false\">\r\n");
    for band in bands {
        xml.push_str("\t\t\t\t<v8ui:item>\r\n");
        push_moxel_chart_plain_literal(xml, "v8ui", "begin", &band.begin, 5);
        push_moxel_chart_plain_literal(xml, "v8ui", "end", &band.end, 5);
        push_moxel_chart_plain_literal(xml, "v8ui", "backColor", &band.back_color, 5);
        push_moxel_chart_namespaced_localized_xml(xml, "v8ui", "text", &band.text, 5);
        push_moxel_chart_namespaced_localized_xml(xml, "v8ui", "tooltip", &band.tooltip, 5);
        xml.push_str("\t\t\t\t</v8ui:item>\r\n");
    }
    xml.push_str("\t\t\t</d3p1:gaugeQualityBands>\r\n");
}

fn push_moxel_chart_namespaced_localized_xml(
    xml: &mut String,
    prefix: &str,
    tag: &str,
    values: &[MoxelLocalizedValue],
    indent: usize,
) {
    let tabs = "\t".repeat(indent);
    if values.is_empty() {
        _ = write!(xml, "{tabs}<{prefix}:{tag}/>\r\n");
        return;
    }
    _ = write!(xml, "{tabs}<{prefix}:{tag}>\r\n");
    for value in values {
        _ = write!(xml, "{tabs}\t<v8:item>\r\n");
        _ = write!(
            xml,
            "{tabs}\t\t<v8:lang>{}</v8:lang>\r\n",
            XmlElementText(&value.lang)
        );
        _ = write!(
            xml,
            "{tabs}\t\t<v8:content>{}</v8:content>\r\n",
            XmlElementText(&value.content)
        );
        _ = write!(xml, "{tabs}\t</v8:item>\r\n");
    }
    _ = write!(xml, "{tabs}</{prefix}:{tag}>\r\n");
}

fn push_moxel_chart_data_items_xml(xml: &mut String, items: &[MoxelChartDataItem]) {
    // Evidence: the target record (`realDataCount == 0`, since
    // `series_count == 0`) publishes no `<d3p1:realDataItems>` element at
    // all, not an empty one -- every pre-existing corpus record has at
    // least one real series and real point, so this case was never
    // exercised before.
    if items.is_empty() {
        return;
    }
    xml.push_str("\t\t\t<d3p1:realDataItems>\r\n");
    for item in items {
        xml.push_str("\t\t\t\t<d3p1:item>\r\n");
        if item.value_is_empty {
            _ = write!(
                xml,
                "\t\t\t\t\t<d3p1:valData xsi:type=\"{}\"/>\r\n",
                item.value_type
            );
        } else {
            _ = write!(
                xml,
                "\t\t\t\t\t<d3p1:valData xsi:type=\"{}\">{}</d3p1:valData>\r\n",
                item.value_type,
                XmlElementText(&item.value)
            );
        }
        xml.push_str("\t\t\t\t\t<d3p1:valInfo xsi:nil=\"true\"/>\r\n");
        if item.tooltip.is_empty() {
            xml.push_str("\t\t\t\t\t<d3p1:toolTip/>\r\n");
        } else {
            _ = write!(
                xml,
                "\t\t\t\t\t<d3p1:toolTip>{}</d3p1:toolTip>\r\n",
                XmlElementText(&item.tooltip)
            );
        }
        xml.push_str("\t\t\t\t</d3p1:item>\r\n");
    }
    xml.push_str("\t\t\t</d3p1:realDataItems>\r\n");
}

/// The fixed `titleArea` block `pointsScale` and `valuesScale` both open
/// with, identical in the one example of each seen so far.
fn push_moxel_chart_scale_title_area_xml(xml: &mut String) {
    xml.push_str("\t\t\t\t<d3p1:titleArea>\r\n");
    xml.push_str("\t\t\t\t\t<d3p1:font kind=\"AutoFont\"/>\r\n");
    xml.push_str("\t\t\t\t\t<d3p1:textColor>auto</d3p1:textColor>\r\n");
    xml.push_str("\t\t\t\t\t<d3p1:backColor>auto</d3p1:backColor>\r\n");
    xml.push_str("\t\t\t\t\t<d3p1:border width=\"1\">\r\n");
    xml.push_str(
        "\t\t\t\t\t\t<v8ui:style xsi:type=\"v8ui:ControlBorderType\">WithoutBorder</v8ui:style>\r\n",
    );
    xml.push_str("\t\t\t\t\t</d3p1:border>\r\n");
    xml.push_str("\t\t\t\t\t<d3p1:borderColor>auto</d3p1:borderColor>\r\n");
    xml.push_str("\t\t\t\t</d3p1:titleArea>\r\n");
}

/// One scale block, written only when at least one of its children is off
/// its default. Children appear in the order the platform writes them:
/// `titleArea`, `labelFormat`, `gridLinesShowMode`, `gridLine`, `labelFont`,
/// `labelColor`, `labelOrientation`. No record of the stand carries
/// `labelFormat` together with any of the four that follow it, so its place
/// in that order is the one the previous writer already used.
fn push_moxel_chart_scale_xml(xml: &mut String, tag: &str, scale: &MoxelChartScale) {
    if scale.is_empty() {
        return;
    }
    _ = write!(xml, "\t\t\t<d3p1:{tag}>\r\n");
    push_moxel_chart_scale_title_area_xml(xml);
    if !scale.label_format.is_empty() {
        push_moxel_chart_localized_xml(xml, "labelFormat", &scale.label_format, 4);
    }
    if let Some(mode) = scale.grid_lines_show_mode {
        push_moxel_chart_literal_indented(xml, "gridLinesShowMode", mode, 4);
    }
    if let Some((width, style)) = scale.grid_line {
        push_moxel_chart_line_xml(xml, "gridLine", &MoxelChartLine { width }, 4, style);
    }
    if let Some(font) = &scale.label_font {
        push_moxel_chart_font_xml_indented(xml, "labelFont", font, 4);
    }
    if let Some(color) = &scale.label_color {
        push_moxel_chart_literal_indented(xml, "labelColor", color, 4);
    }
    if let Some(orientation) = scale.label_orientation {
        push_moxel_chart_literal_indented(xml, "labelOrientation", orientation, 4);
    }
    _ = write!(xml, "\t\t\t</d3p1:{tag}>\r\n");
}

/// A palette block, written only when its record names a palette.
fn push_moxel_chart_palette_xml(xml: &mut String, tag: &str, palette: &MoxelChartPalette) {
    let Some(name) = palette.name else {
        return;
    };
    _ = write!(xml, "\t\t\t<d3p1:{tag}>\r\n");
    push_moxel_chart_literal_indented(xml, "colorPalette", name, 4);
    if let Some(color) = &palette.gradient_start_color {
        push_moxel_chart_literal_indented(xml, "gradientPaletteStartColor", color, 4);
    }
    _ = write!(xml, "\t\t\t</d3p1:{tag}>\r\n");
}

fn push_moxel_chart_rectangle_xml(xml: &mut String, tag: &str, rect: &MoxelChartRectangle) {
    _ = write!(xml, "\t\t\t<d3p1:{tag}>\r\n");
    push_moxel_chart_literal_indented(xml, "left", &rect.left, 4);
    push_moxel_chart_literal_indented(xml, "right", &rect.right, 4);
    push_moxel_chart_literal_indented(xml, "top", &rect.top, 4);
    push_moxel_chart_literal_indented(xml, "bottom", &rect.bottom, 4);
    _ = write!(xml, "\t\t\t</d3p1:{tag}>\r\n");
}

fn push_moxel_chart_axis_xml(xml: &mut String, tag: &str, axis: &MoxelChartAxis) {
    if axis.base_value.is_none()
        && axis.min_value.is_none()
        && axis.max_value.is_none()
        && !axis.min_detection
        && !axis.max_detection
    {
        push_moxel_chart_empty(xml, tag);
        return;
    }
    _ = write!(xml, "\t\t\t<d3p1:{tag}>\r\n");
    if let Some(value) = &axis.base_value {
        _ = write!(
            xml,
            "\t\t\t\t<d3p1:baseValue>{}</d3p1:baseValue>\r\n",
            XmlElementText(value)
        );
    }
    if let Some(value) = &axis.min_value {
        _ = write!(
            xml,
            "\t\t\t\t<d3p1:minValue xsi:type=\"xs:decimal\">{}</d3p1:minValue>\r\n",
            XmlElementText(value)
        );
    }
    if let Some(value) = &axis.max_value {
        _ = write!(
            xml,
            "\t\t\t\t<d3p1:maxValue xsi:type=\"xs:decimal\">{}</d3p1:maxValue>\r\n",
            XmlElementText(value)
        );
    }
    if axis.min_detection {
        xml.push_str(
            "\t\t\t\t<d3p1:minValueDetectionMethod>UseValueWithLimitations\
             </d3p1:minValueDetectionMethod>\r\n",
        );
    }
    if axis.max_detection {
        xml.push_str(
            "\t\t\t\t<d3p1:maxValueDetectionMethod>UseValueWithLimitations\
             </d3p1:maxValueDetectionMethod>\r\n",
        );
    }
    _ = write!(xml, "\t\t\t</d3p1:{tag}>\r\n");
}

fn push_moxel_chart_text(xml: &mut String, tag: &str, value: impl std::fmt::Display) {
    push_moxel_chart_text_indented(xml, tag, value, 3);
}

fn push_moxel_chart_text_indented(
    xml: &mut String,
    tag: &str,
    value: impl std::fmt::Display,
    indent: usize,
) {
    let tabs = "\t".repeat(indent);
    _ = write!(xml, "{tabs}<d3p1:{tag}>{value}</d3p1:{tag}>\r\n");
}

fn push_moxel_chart_bool(xml: &mut String, tag: &str, value: bool) {
    push_moxel_chart_bool_indented(xml, tag, value, 3);
}

fn push_moxel_chart_bool_indented(xml: &mut String, tag: &str, value: bool, indent: usize) {
    push_moxel_chart_text_indented(xml, tag, xml_bool(value), indent);
}

fn push_moxel_chart_literal(xml: &mut String, tag: &str, value: &str) {
    push_moxel_chart_literal_indented(xml, tag, value, 3);
}

fn push_moxel_chart_literal_indented(xml: &mut String, tag: &str, value: &str, indent: usize) {
    push_moxel_chart_plain_literal(xml, "d3p1", tag, value, indent);
}

fn push_moxel_chart_plain_literal(
    xml: &mut String,
    prefix: &str,
    tag: &str,
    value: &str,
    indent: usize,
) {
    let tabs = "\t".repeat(indent);
    _ = write!(
        xml,
        "{tabs}<{prefix}:{tag}>{}</{prefix}:{tag}>\r\n",
        XmlElementText(value)
    );
}

fn push_moxel_chart_empty(xml: &mut String, tag: &str) {
    _ = write!(xml, "\t\t\t<d3p1:{tag}/>\r\n");
}

pub fn push_moxel_merge_xml(xml: &mut String, merge: &MoxelMerge) {
    xml.push_str("\t<merge>\r\n");
    push_moxel_merge_body_xml(xml, merge);
    xml.push_str("\t</merge>\r\n");
}

/// One `<vg>`/`<hg>` element.
///
/// The member order is the record's own -- begin, end, label, open, group
/// marker. `<b>`, `<e>` and `<t>` are pinned by the corpus (745 labelled
/// groups), `<o>` by the ten 1С:УТ records that publish `<o>false</o>`, and
/// `<g>` by the six ERP УХ records that publish `<g>Begin</g>`. No document
/// on the stand publishes `<g>` beside `<t>` or `<o>`, so their relative
/// order is unobserved and this writer follows the storage record rather
/// than inventing one.
pub fn push_moxel_group_xml(xml: &mut String, tag: &str, group: &MoxelVerticalGroup) {
    _ = write!(xml, "\t<{tag}>\r\n");
    _ = write!(xml, "\t\t<b>{}</b>\r\n", group.begin_row);
    if group.end_row != group.begin_row {
        _ = write!(xml, "\t\t<e>{}</e>\r\n", group.end_row);
    }
    if !group.text.is_empty() {
        xml.push_str("\t\t<t>\r\n");
        for item in &group.text {
            xml.push_str("\t\t\t<v8:item>\r\n");
            _ = write!(
                xml,
                "\t\t\t\t<v8:lang>{}</v8:lang>\r\n",
                XmlElementText(&item.lang)
            );
            _ = write!(
                xml,
                "\t\t\t\t<v8:content>{}</v8:content>\r\n",
                XmlElementText(&item.content)
            );
            xml.push_str("\t\t\t</v8:item>\r\n");
        }
        xml.push_str("\t\t</t>\r\n");
    }
    if !group.open {
        xml.push_str("\t\t<o>false</o>\r\n");
    }
    if group.group_begin {
        xml.push_str("\t\t<g>Begin</g>\r\n");
    }
    _ = write!(xml, "\t</{tag}>\r\n");
}

pub fn push_moxel_vertical_unmerge_xml(xml: &mut String, merge: &MoxelMerge) {
    xml.push_str("\t<verticalUnmerge>\r\n");
    push_moxel_merge_body_xml(xml, merge);
    xml.push_str("\t</verticalUnmerge>\r\n");
}

pub fn push_moxel_horizontal_unmerge_xml(xml: &mut String, merge: &MoxelMerge) {
    xml.push_str("\t<horizontalUnmerge>\r\n");
    push_moxel_merge_body_xml(xml, merge);
    xml.push_str("\t</horizontalUnmerge>\r\n");
}

pub fn push_moxel_merge_body_xml(xml: &mut String, merge: &MoxelMerge) {
    _ = write!(xml, "\t\t<r>{}</r>\r\n", merge.row);
    _ = write!(xml, "\t\t<c>{}</c>\r\n", merge.column);
    if merge.height > 0 {
        _ = write!(xml, "\t\t<h>{}</h>\r\n", merge.height);
    }
    if merge.width > 0 {
        _ = write!(xml, "\t\t<w>{}</w>\r\n", merge.width);
    }
    if let Some(columns_id) = &merge.columns_id {
        _ = write!(xml, "\t\t<columnsID>{columns_id}</columnsID>\r\n");
    }
}

pub fn push_moxel_line_xml(xml: &mut String, line: &MoxelLine) {
    if line == &MoxelLine::UNSTYLED {
        xml.push_str("\t<line width=\"0\" gap=\"false\"/>\r\n");
        return;
    }
    _ = write!(
        xml,
        "\t<line width=\"{}\" gap=\"{}\">\r\n",
        line.width, line.gap
    );
    _ = write!(
        xml,
        "\t\t<v8ui:style xsi:type=\"{}\">{}</v8ui:style>\r\n",
        line.line_type, line.style
    );
    xml.push_str("\t</line>\r\n");
}

pub fn push_moxel_font_xml(xml: &mut String, font: &MoxelFont) {
    xml.push_str("\t<font");
    if let Some(ref_name) = &font.ref_name {
        if ref_name.starts_with("sys:") {
            xml.push_str(" xmlns:sys=\"http://v8.1c.ru/8.1/data/ui/fonts/system\"");
        }
        _ = write!(xml, " ref=\"{}\"", XmlText(ref_name));
    }
    if let Some(face_name) = &font.face_name {
        _ = write!(xml, " faceName=\"{}\"", XmlText(face_name));
    }
    if let Some(height) = &font.height {
        _ = write!(xml, " height=\"{}\"", XmlText(height));
    }
    // A member the descriptor's mask does not carry is a member the platform
    // does not write, so each attribute is emitted exactly when it is present.
    for (member, name) in [
        (font.bold, "bold"),
        (font.italic, "italic"),
        (font.underline, "underline"),
        (font.strikeout, "strikeout"),
    ] {
        if let Some(value) = member {
            _ = write!(xml, " {name}=\"{value}\"");
        }
    }
    _ = write!(xml, " kind=\"{}\"", font.kind);
    if let Some(scale) = font.scale {
        _ = write!(xml, " scale=\"{scale}\"");
    }
    xml.push_str("/>\r\n");
}

pub fn push_moxel_named_item_xml(xml: &mut String, named_item: &MoxelNamedItem) {
    match named_item {
        MoxelNamedItem::Cells(area) => push_moxel_area_xml(xml, area),
        MoxelNamedItem::Drawing { name, drawing_id } => {
            xml.push_str("\t<namedItem xsi:type=\"NamedItemDrawing\">\r\n");
            _ = write!(xml, "\t\t<name>{}</name>\r\n", XmlElementText(name));
            _ = write!(xml, "\t\t<drawingID>{drawing_id}</drawingID>\r\n");
            xml.push_str("\t</namedItem>\r\n");
        }
    }
}

pub fn push_moxel_area_xml(xml: &mut String, area: &MoxelArea) {
    xml.push_str("\t<namedItem xsi:type=\"NamedItemCells\">\r\n");
    _ = write!(xml, "\t\t<name>{}</name>\r\n", XmlElementText(&area.name));
    xml.push_str("\t\t<area>\r\n");
    _ = write!(xml, "\t\t\t<type>{}</type>\r\n", area.area_type);
    _ = write!(xml, "\t\t\t<beginRow>{}</beginRow>\r\n", area.begin_row);
    _ = write!(xml, "\t\t\t<endRow>{}</endRow>\r\n", area.end_row);
    _ = write!(
        xml,
        "\t\t\t<beginColumn>{}</beginColumn>\r\n",
        area.begin_column
    );
    _ = write!(xml, "\t\t\t<endColumn>{}</endColumn>\r\n", area.end_column);
    if let Some(columns_id) = &area.columns_id {
        _ = write!(
            xml,
            "\t\t\t<columnsID>{}</columnsID>\r\n",
            XmlText(columns_id)
        );
    }
    xml.push_str("\t\t</area>\r\n");
    xml.push_str("\t</namedItem>\r\n");
}

pub fn push_moxel_document_area_xml(xml: &mut String, tag: &str, area: &MoxelArea) {
    _ = write!(xml, "\t<{tag}>\r\n");
    _ = write!(xml, "\t\t<type>{}</type>\r\n", area.area_type);
    _ = write!(xml, "\t\t<beginRow>{}</beginRow>\r\n", area.begin_row);
    _ = write!(xml, "\t\t<endRow>{}</endRow>\r\n", area.end_row);
    _ = write!(
        xml,
        "\t\t<beginColumn>{}</beginColumn>\r\n",
        area.begin_column
    );
    _ = write!(xml, "\t\t<endColumn>{}</endColumn>\r\n", area.end_column);
    if let Some(columns_id) = &area.columns_id {
        _ = write!(
            xml,
            "\t\t<columnsID>{}</columnsID>\r\n",
            XmlText(columns_id)
        );
    }
    _ = write!(xml, "\t</{tag}>\r\n");
}

fn unmeasured_value_list_writer_error() -> MxlDiagnostic {
    MxlDiagnostic::writer(
        "mxl.writer.value-list-profile",
        "an unmeasured ValueList profile cannot be published",
    )
}

fn validate_moxel_row_values(row: &MoxelRow) -> Result<(), MxlDiagnostic> {
    if row.cells.iter().any(|cell| {
        cell.value
            .iter()
            .chain(&cell.detail_value)
            .any(MoxelCellValue::has_unmeasured_value_list)
    }) {
        return Err(unmeasured_value_list_writer_error());
    }
    Ok(())
}

/// Append a complete row, or leave `xml` unchanged on an unmeasured value.
pub fn push_moxel_row_xml(
    xml: &mut String,
    row: &MoxelRow,
    output_format_index_map: &BTreeMap<usize, usize>,
    emit_first_format_index: bool,
) -> Result<(), MxlDiagnostic> {
    validate_moxel_row_values(row)?;
    // Every element below is appended piece by piece: a template of ERP УХ
    // publishes hundreds of thousands of cells, and formatting each element
    // through `write!` cost more than the rest of the writer together.
    xml.push_str("\t<rowsItem>\r\n\t\t<index>");
    push_decimal(xml, row.index);
    xml.push_str("</index>\r\n");
    if let Some(index_to) = row.index_to {
        xml.push_str("\t\t<indexTo>");
        push_decimal(xml, index_to);
        xml.push_str("</indexTo>\r\n");
    }
    xml.push_str("\t\t<row>\r\n");
    let format_index = output_format_index_map
        .get(&row.format_index)
        .copied()
        .unwrap_or(row.format_index);
    if let Some(columns_id) = &row.columns_id {
        _ = write!(
            xml,
            "\t\t\t<columnsID>{}</columnsID>\r\n",
            XmlText(columns_id)
        );
    }
    let explicit_source_format_collapsed_to_one = format_index == 1
        && row
            .source_format_index
            .is_some_and(|source_format_index| source_format_index > 1);
    let leading_shared_default_shifted_row_format = format_index == 2
        && row.format_index == 1
        && row.source_format_index == Some(1)
        && output_format_index_map.get(&1).copied() == Some(2);
    if format_index > 1 && !leading_shared_default_shifted_row_format
        || (emit_first_format_index && format_index == 1)
        || explicit_source_format_collapsed_to_one
    {
        xml.push_str("\t\t\t<formatIndex>");
        push_decimal(xml, format_index);
        xml.push_str("</formatIndex>\r\n");
    }
    if row.cells.is_empty() {
        xml.push_str("\t\t\t<empty>true</empty>\r\n");
        xml.push_str("\t\t</row>\r\n\t</rowsItem>\r\n");
        return Ok(());
    }
    let mut expected_column = 0usize;
    for cell in &row.cells {
        xml.push_str("\t\t\t<c>\r\n");
        if cell.column_index != expected_column {
            xml.push_str("\t\t\t\t<i>");
            push_decimal(xml, cell.column_index);
            xml.push_str("</i>\r\n");
        }
        xml.push_str("\t\t\t\t<c>\r\n");
        let cell_format_index = if cell.format_index == 0 {
            0
        } else {
            output_format_index_map
                .get(&cell.format_index)
                .copied()
                .unwrap_or(cell.format_index)
        };
        xml.push_str("\t\t\t\t\t<f>");
        push_decimal(xml, cell_format_index);
        xml.push_str("</f>\r\n");
        let text_element = if cell.formatted_text { "tfl" } else { "tl" };
        if !cell.text.is_empty() {
            xml.push_str("\t\t\t\t\t<");
            xml.push_str(text_element);
            xml.push_str(">\r\n");
            for item in &cell.text {
                xml.push_str("\t\t\t\t\t\t<v8:item>\r\n");
                // The empty language is spelled by the self-closed element.
                // Evidence (all eight native corpora): `<v8:lang></v8:lang>`
                // does not occur once, while `<v8:lang/>` occurs in four
                // files - two of them, ERP УХ's `ChartsOfAccounts/МСФО.xml`
                // and `DataProcessors/анлУправлениеПоставляемымиПанелями1С\
                // Аналитика/Forms/Форма/Ext/Form.xml`, are written byte-exact
                // through other writers that already self-close it.
                if item.lang.is_empty() {
                    xml.push_str("\t\t\t\t\t\t\t<v8:lang/>\r\n");
                } else {
                    push_xml_text_element(xml, "\t\t\t\t\t\t\t", "v8:lang", &item.lang);
                }
                push_xml_text_element(xml, "\t\t\t\t\t\t\t", "v8:content", &item.content);
                xml.push_str("\t\t\t\t\t\t</v8:item>\r\n");
            }
            xml.push_str("\t\t\t\t\t</");
            xml.push_str(text_element);
            xml.push_str(">\r\n");
        } else if cell.empty_text {
            xml.push_str("\t\t\t\t\t<");
            xml.push_str(text_element);
            xml.push_str("/>\r\n");
        }
        if let Some(parameter) = &cell.parameter {
            push_xml_text_element(xml, "\t\t\t\t\t", "parameter", parameter);
        }
        // Member publication order below is evidence-derived, not the storage
        // record's own slot order (control, value, detail_value, detailParameter,
        // pictureParameter, text, note) and not a simple reversal of it either.
        // Full corpus scan (native ERP УХ 3.2.12.6, every `<c><c>...</c></c>` cell
        // body carrying two or more of these members -- 40,632 multi-member cells
        // across the whole `uh` corpus, every member form -- `xsi:type`, `xsi:nil`
        // and the bare `<r>` a stored reference collapses to -- counted separately)
        // found zero contradictions for this split:
        //
        // `value` is early ONLY when it is not a reference: a literal/typed or nil
        // `<v>` always precedes detailParameter (1,700 co-occurrences) and control
        // (15,149), and always follows text/parameter (128) when both are present.
        // A *referenced* value (`<r>`, `MoxelCellValue::Reference`) behaves like
        // `detail_value` instead: whenever it coexists with detailParameter or
        // parameter, `<r>` is always the later element (3 and 9 co-occurrences,
        // zero counter-examples) -- two previously-exact files broke when an
        // earlier version of this fix treated every `value` variant alike and
        // moved reference values ahead of detailParameter too.
        //
        // `detail_value` (any variant -- typed 113/24 co-occurrences with
        // text/note, nil 42/38 with parameter/detailParameter) is always late:
        // it always follows text/parameter/detailParameter, matching the
        // referenced-value case above, and (from the 5 co-occurrences where a
        // literal `value` and a `detail_value` both appear) always follows a
        // literal `value` too.
        //
        // detailParameter always precedes control (9, the only triple combo in
        // the corpus) and note (129); pictureParameter and note both follow
        // detailParameter on the rare cases they coexist with it. `control` was
        // previously emitted first, ahead of every other member -- the reverse of
        // where the platform actually places it.
        let value_is_reference = matches!(cell.value, Some(MoxelCellValue::Reference(_)));
        if let Some(value) = &cell.value
            && !value_is_reference
        {
            push_moxel_cell_value_xml(xml, "v", value)?;
        }
        if let Some(detail_parameter) = &cell.detail_parameter {
            push_xml_text_element(xml, "\t\t\t\t\t", "detailParameter", detail_parameter);
        }
        if let Some(value) = &cell.value
            && value_is_reference
        {
            push_moxel_cell_value_xml(xml, "v", value)?;
        }
        if let Some(detail_value) = &cell.detail_value {
            push_moxel_cell_value_xml(xml, "d", detail_value)?;
        }
        if let Some(picture_parameter) = &cell.picture_parameter {
            push_xml_text_element(xml, "\t\t\t\t\t", "pictureParameter", picture_parameter);
        }
        if let Some(note) = &cell.note {
            push_moxel_note_xml(xml, note, output_format_index_map);
        }
        if let Some(control) = &cell.control {
            push_moxel_cell_control_xml(xml, control);
        }
        xml.push_str("\t\t\t\t</c>\r\n");
        xml.push_str("\t\t\t</c>\r\n");
        expected_column = cell.column_index + 1;
    }
    xml.push_str("\t\t</row>\r\n\t</rowsItem>\r\n");
    Ok(())
}

/// Publishes one typed cell member.
///
/// A stored reference always publishes as `<r>`, whichever member carries it;
/// every other spelling keeps the member's own element name and carries the
/// XSD type the platform writes for it.
fn push_moxel_cell_value_xml(
    xml: &mut String,
    element: &str,
    value: &MoxelCellValue,
) -> Result<(), MxlDiagnostic> {
    push_moxel_typed_value_xml(xml, element, value, 5)
}

/// The shared typed-value writer `push_moxel_cell_value_xml` calls at its
/// fixed cell-member depth (5 tabs). `Structure` recurses into it one level
/// deeper per nesting level (`<v8:Property>` at `depth+1`, its own
/// `<v8:Value>` at `depth+2`) -- evidenced depths for `sslbase`'s and
/// `ssl`-demo's `БлокируемыеОбъекты` template, whose `<d xsi:type=
/// "v8:Structure">` sits at the member's own 5 tabs, `<v8:Property>` at 6 and
/// `<v8:Value>` at 7.
fn push_moxel_typed_value_xml(
    xml: &mut String,
    element: &str,
    value: &MoxelCellValue,
    depth: usize,
) -> Result<(), MxlDiagnostic> {
    if value.has_unmeasured_value_list() {
        return Err(unmeasured_value_list_writer_error());
    }
    let indent = "\t".repeat(depth);
    match value {
        MoxelCellValue::Nil => {
            _ = write!(xml, "{indent}<{element} xsi:nil=\"true\"/>\r\n");
        }
        MoxelCellValue::Boolean(value) => {
            _ = write!(
                xml,
                "{indent}<{element} xsi:type=\"xs:boolean\">{}</{element}>\r\n",
                if *value { "true" } else { "false" }
            );
        }
        MoxelCellValue::Text(text) if text.is_empty() => {
            _ = write!(xml, "{indent}<{element} xsi:type=\"xs:string\"/>\r\n");
        }
        MoxelCellValue::Text(text) => {
            _ = write!(
                xml,
                "{indent}<{element} xsi:type=\"xs:string\">{}</{element}>\r\n",
                XmlElementText(text)
            );
        }
        MoxelCellValue::Number(number) => {
            _ = write!(
                xml,
                "{indent}<{element} xsi:type=\"xs:decimal\">{number}</{element}>\r\n"
            );
        }
        MoxelCellValue::DateTime(stamp) => {
            _ = write!(
                xml,
                "{indent}<{element} xsi:type=\"xs:dateTime\">{}-{}-{}T{}:{}:{}</{element}>\r\n",
                &stamp[0..4],
                &stamp[4..6],
                &stamp[6..8],
                &stamp[8..10],
                &stamp[10..12],
                &stamp[12..14]
            );
        }
        MoxelCellValue::Reference(index) => {
            _ = write!(xml, "{indent}<r>{index}</r>\r\n");
        }
        MoxelCellValue::Structure(properties) => {
            _ = write!(xml, "{indent}<{element} xsi:type=\"v8:Structure\">\r\n");
            let property_indent = "\t".repeat(depth + 1);
            for (key, property_value) in properties {
                _ = write!(
                    xml,
                    "{property_indent}<v8:Property name=\"{}\">\r\n",
                    XmlText(key)
                );
                push_moxel_typed_value_xml(xml, "v8:Value", property_value, depth + 2)?;
                _ = write!(xml, "{property_indent}</v8:Property>\r\n");
            }
            _ = write!(xml, "{indent}</{element}>\r\n");
        }
        MoxelCellValue::Array(values) => {
            _ = write!(xml, "{indent}<{element} xsi:type=\"v8:Array\">\r\n");
            for value in values {
                push_moxel_typed_value_xml(xml, "v8:Value", value, depth + 1)?;
            }
            _ = write!(xml, "{indent}</{element}>\r\n");
        }
        MoxelCellValue::EmptyValueList => {
            let kind = ibcmd_schema::spreadsheet_value_list::XML_TYPE;
            _ = write!(xml, "{indent}<{element} xsi:type=\"{kind}\">\r\n");
            _ = write!(
                xml,
                "{indent}\t<v8:valueType/>\r\n{indent}\t<v8:lastId xsi:type=\"xs:decimal\">0</v8:lastId>\r\n"
            );
            _ = write!(xml, "{indent}</{element}>\r\n");
        }
        MoxelCellValue::UnmeasuredValueList => {
            return Err(unmeasured_value_list_writer_error());
        }
    }
    Ok(())
}

/// Publishes an embedded control blob verbatim.
fn push_moxel_cell_control_xml(xml: &mut String, control: &str) {
    _ = write!(
        xml,
        "\t\t\t\t\t<control xsi:type=\"xs:base64Binary\">{control}</control>\r\n"
    );
}

fn push_moxel_note_xml(
    xml: &mut String,
    note: &MoxelNote,
    output_format_index_map: &BTreeMap<usize, usize>,
) {
    let format_index = output_format_index_map
        .get(&note.format_index)
        .copied()
        .unwrap_or(note.format_index);
    xml.push_str("\t\t\t\t\t<note>\r\n");
    xml.push_str("\t\t\t\t\t\t<drawingType>Comment</drawingType>\r\n");
    xml.push_str("\t\t\t\t\t\t<id>0</id>\r\n");
    _ = write!(
        xml,
        "\t\t\t\t\t\t<formatIndex>{format_index}</formatIndex>\r\n"
    );
    xml.push_str("\t\t\t\t\t\t<text>\r\n");
    for item in &note.text {
        xml.push_str("\t\t\t\t\t\t\t<v8:item>\r\n");
        _ = write!(
            xml,
            "\t\t\t\t\t\t\t\t<v8:lang>{}</v8:lang>\r\n",
            XmlElementText(&item.lang)
        );
        _ = write!(
            xml,
            "\t\t\t\t\t\t\t\t<v8:content>{}</v8:content>\r\n",
            XmlElementText(&item.content)
        );
        xml.push_str("\t\t\t\t\t\t\t</v8:item>\r\n");
    }
    xml.push_str("\t\t\t\t\t\t</text>\r\n");
    _ = write!(
        xml,
        "\t\t\t\t\t\t<beginRow>{}</beginRow>\r\n",
        note.begin_row
    );
    _ = write!(
        xml,
        "\t\t\t\t\t\t<beginRowOffset>{}</beginRowOffset>\r\n",
        note.begin_row_offset
    );
    _ = write!(xml, "\t\t\t\t\t\t<endRow>{}</endRow>\r\n", note.end_row);
    _ = write!(
        xml,
        "\t\t\t\t\t\t<endRowOffset>{}</endRowOffset>\r\n",
        note.end_row_offset
    );
    _ = write!(
        xml,
        "\t\t\t\t\t\t<beginColumn>{}</beginColumn>\r\n",
        note.begin_column
    );
    _ = write!(
        xml,
        "\t\t\t\t\t\t<beginColumnOffset>{}</beginColumnOffset>\r\n",
        note.begin_column_offset
    );
    _ = write!(
        xml,
        "\t\t\t\t\t\t<endColumn>{}</endColumn>\r\n",
        note.end_column
    );
    _ = write!(
        xml,
        "\t\t\t\t\t\t<endColumnOffset>{}</endColumnOffset>\r\n",
        note.end_column_offset
    );
    _ = write!(
        xml,
        "\t\t\t\t\t\t<autoSize>{}</autoSize>\r\n",
        xml_bool(note.auto_size)
    );
    xml.push_str("\t\t\t\t\t\t<pictureSize>Stretch</pictureSize>\r\n");
    xml.push_str("\t\t\t\t\t</note>\r\n");
}

#[cfg(test)]
mod moxel_exact_parity_tests {
    use super::*;

    #[test]
    fn legacy_absolute_font_uses_the_native_scale_without_a_scale_slot() {
        let raw = r#"{6,0,0,83,0,0,0,700,0,0,0,204,0,0,0,34,"Arial",1}"#;
        let refs = BTreeMap::new();
        let font = parse_moxel_font(raw, &refs).unwrap();
        assert_eq!(font.face_name.as_deref(), Some("Arial"));
        assert_eq!(font.height.as_deref(), Some("8.3"));
        assert_eq!(font.bold, Some(true));
        assert_eq!(font.scale, Some(100));
        assert!(parse_moxel_font(&raw.replace(",1}", ",1,100}"), &refs).is_none());
    }

    #[test]
    fn windows_slots_name_every_ordinal_and_refuse_unknown_ones() {
        let refs = BTreeMap::new();
        assert_eq!(
            parse_moxel_style_ref_slot("{3,1,{-1}}", &refs)
                .flatten()
                .as_deref(),
            Some("windows:MiddleGradientActiveCaption")
        );
        assert_eq!(
            parse_moxel_style_ref_slot("{3,1,{-2}}", &refs)
                .flatten()
                .as_deref(),
            Some("windows:MiddleGradientInactiveCaption")
        );
        // Code 0 is the platform's own `ScrollBar`: the `Макеты/Макет1` body
        // stores `{3,1,{0}}` and the platform exports `d3p1:ScrollBar`.
        assert_eq!(
            parse_moxel_style_ref_slot("{3,1,{0}}", &refs)
                .flatten()
                .as_deref(),
            Some("windows:ScrollBar")
        );
        assert_eq!(parse_moxel_style_ref_slot("{3,1,{-3}}", &refs), None);
        assert_eq!(parse_moxel_style_ref_slot("{3,1,{999}}", &refs), None);
        // `-18` is the standard control border, not a colour.
        assert_eq!(parse_moxel_style_ref_slot("{3,3,{-18}}", &refs), None);
    }

    /// An unknown colour code must refuse the palette, not make it disappear:
    /// the run is still recognisable as a typed palette, so the strict pass
    /// reaches it and answers `Err`, which the decoder turns into a failure.
    #[test]
    fn an_unknown_windows_code_refuses_the_whole_palette() {
        let refs = BTreeMap::new();
        let fields = ["1", "{3,1,{999}}"];
        assert_eq!(locate_moxel_style_ref_palette_span(&fields, &refs), Err(()));
        // A known code with the same shape locates.
        let known = ["1", "{3,1,{0}}"];
        assert!(locate_moxel_style_ref_palette_span(&known, &refs).is_ok());
    }

    /// The report palette keeps its zeroed Windows slots as placeholders and
    /// synthesises `FormTextColor` in slot 1; it must not publish `ScrollBar`
    /// there, which is what code 0 now means elsewhere.
    #[test]
    fn the_report_palette_keeps_zero_windows_slots_as_placeholders() {
        let refs = BTreeMap::new();
        let fields = [
            "5",
            "{3,1,{0}}",
            "{3,1,{0}}",
            "{3,3,{-28}}",
            "{3,1,{0}}",
            "{3,4,{0}}",
        ];
        let palette = parse_moxel_style_refs(&fields, &refs);
        assert_eq!(
            palette,
            vec![
                None,
                Some("style:FormTextColor".to_string()),
                Some("style:ReportLineColor".to_string()),
                None,
                Some("auto".to_string()),
            ]
        );
    }

    #[test]
    fn report_palette_recovery_preserves_an_explicit_scrollbar_override() {
        let refs = BTreeMap::new();
        let fields = [
            "6",
            "{3,1,{0}}",
            "{3,1,{0}}",
            "{3,3,{-28}}",
            "{3,1,{0}}",
            "{3,4,{0}}",
            "{3,1,{0}}",
            "{1,3,{3,1,{0}}}",
        ];
        let palette = parse_moxel_style_refs(&fields, &refs);
        assert_eq!(
            palette,
            vec![
                None,
                Some("style:FormTextColor".to_string()),
                Some("style:ReportLineColor".to_string()),
                Some("windows:ScrollBar".to_string()),
                Some("auto".to_string()),
                Some("windows:ScrollBar".to_string()),
            ]
        );
    }

    #[test]
    fn report_palette_is_detected_through_its_explicit_line_colour() {
        let fields = [
            "5",
            "{3,1,{0}}",
            "{3,1,{0}}",
            "{3,0,{8765644}}",
            "{3,1,{0}}",
            "{3,4,{0}}",
            "{1,2,{3,3,{-28}}}",
        ];
        assert_eq!(
            parse_moxel_style_refs(&fields, &BTreeMap::new()),
            vec![
                None,
                Some("style:FormTextColor".to_string()),
                Some("style:ReportLineColor".to_string()),
                None,
                Some("auto".to_string()),
            ]
        );
    }

    #[test]
    fn revision_four_background_keeps_its_dialect_spelling() {
        let refs = BTreeMap::new();
        let gray = parse_moxel_style_ref_slot("{4,4,{15},5}", &refs).unwrap();
        let red = parse_moxel_style_ref_slot("{4,4,{2},5}", &refs).unwrap();
        let mut modern = String::new();
        push_moxel_format_color(&mut modern, "backColor", gray.as_deref());
        push_moxel_format_color(&mut modern, "backColor", red.as_deref());
        push_moxel_format_color(&mut modern, "textColor", gray.as_deref());
        let namespace = "http://v8.1c.ru/8.1/data/ui/colors/palette";
        let red_line = format!("\t\t<backColor xmlns:pal=\"{namespace}\">pal:Red</backColor>\r\n");
        let gray_text =
            format!("\t\t<textColor xmlns:pal=\"{namespace}\">pal:Gray</textColor>\r\n");
        assert_eq!(
            modern,
            format!(
                "\t\t<backColor xmlns:pal=\"{namespace}\">pal:Gray</backColor>\r\n{red_line}{gray_text}"
            )
        );
        assert_eq!(
            with_moxel_2_20_color_defaults(modern.clone()),
            format!("\t\t<backColor>auto</backColor>\r\n{red_line}{gray_text}")
        );
        let document = moxel_bind_palette_at_document_root(format!(
            "<document xmlns:style=\"http://v8.1c.ru/8.1/data/ui/style\">{modern}</document>"
        ));
        assert_eq!(document.matches("xmlns:pal=").count(), 1);
        assert!(document.contains("<backColor>pal:Gray</backColor>"));
        let legacy = with_moxel_2_20_color_defaults(document);
        assert_eq!(legacy.matches("xmlns:pal=").count(), 1);
        assert!(legacy.contains("<backColor>auto</backColor>"));
        assert!(legacy.contains("<backColor>pal:Red</backColor>"));
        let gray_only = format!(
            "<document xmlns:pal=\"{namespace}\"><backColor>pal:Gray</backColor><v8:content>pal:cell text</v8:content></document>"
        );
        assert_eq!(
            with_moxel_2_20_color_defaults(gray_only),
            "<document><backColor>auto</backColor><v8:content>pal:cell text</v8:content></document>"
        );
        assert_eq!(
            with_moxel_2_20_color_defaults("<backColor>pal:Gray</backColor>".into()),
            "<backColor>auto</backColor>"
        );
    }

    /// Kind 7 is an ellipse: the platform stores it in the tail-less record and
    /// exports `<drawingType>Ellipse</drawingType>`.
    #[test]
    fn an_ellipse_drawing_record_decodes() {
        let drawing = parse_moxel_drawing("{\n{0,21},7,2,8,60,42,3,14,84,3,3,0}", &BTreeMap::new())
            .expect("ellipse drawing");
        assert_eq!(drawing.id, 3);
        assert!(matches!(drawing.kind, MoxelDrawingKind::Shape("Ellipse")));
    }

    /// A record with the full drawing head that cannot be decoded is reported,
    /// so the document fails instead of exporting without the shape.
    #[test]
    fn an_undecodable_drawing_is_reported() {
        let field = "{{0,21},10,2,17,177,3,4,21,21,9,5,\
a8b97779-1a4b-4059-b09c-807f86d2a461,{0},0}";
        let fields = [field];
        assert!(moxel_undecodable_drawing(&fields, &BTreeMap::new()).is_some());
        // A note (kind 6) is not a `<drawing>` and is not a loss.
        let note = "{{0,21},6,2,8,60,42,3,14,84,3,3,0,{0}}";
        assert!(moxel_undecodable_drawing(&[note], &BTreeMap::new()).is_none());
    }

    #[test]
    fn kind4_object_drawing_decodes_known_types_and_rejects_unknown_ones() {
        let drawing_a = "{{0,1},4,0,0,0,0,1,1,0,0,1,621e95f1-064f-11d4-9400-008048da11f9,\
{{3,5c4eb2bc-9ba3-4c78-8799-8322eb1b0bea,{0},2,{#base64:AA==},8,100,100,{#base64:AA==},{0}}},0}";
        let parsed_a =
            parse_moxel_drawing(drawing_a, &BTreeMap::new()).expect("DrawingA must decode");
        assert!(matches!(parsed_a.kind, MoxelDrawingKind::Object));
        assert!(!parsed_a.auto_size);

        let drawing_b_auto = "{{0,1},4,0,0,0,0,1,1,0,0,2,621e95f1-064f-11d4-9400-008048da11f9,\
{{3,44f02ecc-3c4a-4473-ad07-b0db9048ad9f,{0},2,{#base64:AA==},8,100,100,{#base64:AA==},{0}}},1}";
        let parsed_b = parse_moxel_drawing(drawing_b_auto, &BTreeMap::new())
            .expect("DrawingB with autoSize=1 must decode");
        assert!(matches!(parsed_b.kind, MoxelDrawingKind::Object));
        assert!(parsed_b.auto_size);

        let nil_13 = "{{0,1},4,0,0,0,0,1,1,0,0,3,00000000-0000-0000-0000-000000000000,0}";
        let parsed_nil = parse_moxel_drawing(nil_13, &BTreeMap::new())
            .expect("13-field nil-UUID Object must decode");
        assert!(matches!(parsed_nil.kind, MoxelDrawingKind::Object));
        assert!(!parsed_nil.auto_size);

        // Unknown kind-4 UUID (e.g. Chart UUID serialized as base64Binary) must fail closed.
        let unknown_uuid = "{{0,1},4,0,0,0,0,1,1,0,0,4,a8b97779-1a4b-4059-b09c-807f86d2a461,\
{{3,5c4eb2bc-9ba3-4c78-8799-8322eb1b0bea,{0},2,{#base64:AA==},8,100,100,{#base64:AA==},{0}}},0}";
        assert!(parse_moxel_drawing(unknown_uuid, &BTreeMap::new()).is_none());
        let diag = moxel_undecodable_drawing(&[unknown_uuid], &BTreeMap::new())
            .expect("unknown kind-4 UUID must report diagnostic");
        assert!(
            diag.contains("object drawing type a8b97779-1a4b-4059-b09c-807f86d2a461"),
            "unexpected diagnostic: {diag}"
        );

        // Malformed kind-4 payload must fail closed.
        let bad_payload = "{{0,1},4,0,0,0,0,1,1,0,0,5,621e95f1-064f-11d4-9400-008048da11f9,{0},0}";
        assert!(parse_moxel_drawing(bad_payload, &BTreeMap::new()).is_none());
    }

    #[test]
    fn undecodable_chart_and_gantt_diagnostics_report_nested_chart_versions() {
        let unsupported_chart = "{{0,1},10,0,0,0,0,1,1,0,0,1,\
a8b97779-1a4b-4059-b09c-807f86d2a461,{{11},{52,0,0}},0}";
        let chart_diag = moxel_undecodable_drawing(&[unsupported_chart], &BTreeMap::new())
            .expect("chart v52 must be reported");
        assert!(
            chart_diag.contains("chart version 52"),
            "missing chart version in diagnostic: {chart_diag}"
        );

        let unsupported_gantt = "{{0,1},10,0,0,0,0,1,1,0,0,1,\
e5fdc112-5c84-4a16-9728-72b85692b6e2,{{17,{0,{11},{99,0,0}},0}},0}";
        let gantt_diag = moxel_undecodable_drawing(&[unsupported_gantt], &BTreeMap::new())
            .expect("gantt with chart v99 must be reported");
        assert!(
            gantt_diag.contains("gantt chart version 17 (chart version 99)"),
            "missing gantt/nested chart version in diagnostic: {gantt_diag}"
        );
    }

    #[test]
    fn chart_rejection_reports_stage_without_drawing_contents() {
        let seed = include_str!(
            "../../../tests/fixtures/native-evidence/8.3.27.2214/moxel-chart-series-count-zero/raw/empty-no-extended-scales.txt"
        );
        let payload = split_1c_braced_fields(seed, 0).unwrap();
        let body = split_1c_braced_fields(payload[1], 0).unwrap();
        let diagnostic = |fields: &[&str]| {
            let payload = format!("{{{{11}},{{{}}}}}", fields.join(","));
            let drawing =
                format!("{{{{0,1}},10,0,0,0,0,1,1,0,0,1,{MOXEL_CHART_TYPE_UUID},{payload},0}}");
            moxel_undecodable_drawing(&[&drawing], &BTreeMap::new())
        };
        assert_eq!(diagnostic(&body), None);

        // This empty chart has one mandatory extra series and its tail starts at 18.
        for (index, stage) in [(5, "series"), (18 + 40, "front")] {
            let mut changed = body.to_vec();
            changed[index] = "2";
            assert_eq!(
                diagnostic(&changed),
                Some(format!("chart version 74: {stage}"))
            );
        }
        assert_eq!(
            diagnostic(&body[..body.len() - 1]).as_deref(),
            Some("chart version 74: post length (expected 97, got 96)")
        );
    }

    #[test]
    fn legacy_chart_v53_and_v54_accept_optional_trailing_zero_and_refuse_nonzero() {
        let v53 =
            include_str!("../../../tests/fixtures/v009-moxel-legacy/chart-v53-payload.txt").trim();
        let v53_plus_zero = v53.strip_suffix("}}").unwrap().to_owned() + ",0}}";
        let v53_plus_nonzero = v53.strip_suffix("}}").unwrap().to_owned() + ",1}}";
        assert_eq!(
            parse_and_render_moxel_chart_for_test(&v53_plus_zero),
            parse_and_render_moxel_chart_for_test(v53)
        );
        assert!(parse_and_render_moxel_chart_for_test(&v53_plus_nonzero).is_none());

        let v54 =
            include_str!("../../../tests/fixtures/v009-moxel-legacy/chart-v54-payload.txt").trim();
        let v54_plus_zero = v54.strip_suffix("}}").unwrap().to_owned() + ",0}}";
        let v54_plus_nonzero = v54.strip_suffix("}}").unwrap().to_owned() + ",2}}";
        assert_eq!(
            parse_and_render_moxel_chart_for_test(&v54_plus_zero),
            parse_and_render_moxel_chart_for_test(v54)
        );
        assert!(parse_and_render_moxel_chart_for_test(&v54_plus_nonzero).is_none());
    }

    #[test]
    fn group_and_header_colors_bind_the_native_document_namespace() {
        for (tag, _) in MOXEL_GROUP_HEADER_COLOR_ROLES {
            for (color, attributes, text) in [
                (
                    "d3p1:White",
                    " xmlns:d2p1=\"http://v8.1c.ru/8.1/data/ui/colors/web\"",
                    "d2p1:White",
                ),
                (
                    "windows:ButtonShadow",
                    " xmlns:d2p1=\"http://v8.1c.ru/8.1/data/ui/colors/windows\"",
                    "d2p1:ButtonShadow",
                ),
                ("style:FieldBackColor", "", "style:FieldBackColor"),
                ("#12AB34", "", "#12AB34"),
                (
                    "pal:Gray",
                    " xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\"",
                    "pal:Gray",
                ),
                ("style:A&<\"", "", "style:A&amp;&lt;&quot;"),
            ] {
                let mut xml = String::new();
                push_moxel_group_header_color_xml(&mut xml, tag, color);
                assert_eq!(xml, format!("\t<{tag}{attributes}>{text}</{tag}>\r\n"));
            }
        }
        let mut format = String::new();
        push_moxel_format_color(&mut format, "backColor", Some("d3p1:White"));
        assert_eq!(
            format,
            "\t\t<backColor xmlns:d3p1=\"http://v8.1c.ru/8.1/data/ui/colors/web\">d3p1:White</backColor>\r\n"
        );
        // A revision-four palette colour carries its own namespace, or the
        // recompiler cannot resolve the QName.
        let mut palette = String::new();
        push_moxel_format_color(&mut palette, "backColor", Some("pal:Gray"));
        assert_eq!(
            palette,
            "\t\t<backColor xmlns:pal=\"http://v8.1c.ru/8.1/data/ui/colors/palette\">pal:Gray</backColor>\r\n"
        );
    }

    /// The built-in type table these tests decode with. None of their bodies
    /// carries a value-type `Pattern`, so the table is never asked.
    fn no_builtin_types(_type_id: &str) -> Option<&'static str> {
        None
    }

    /// Fixture: `tests/fixtures/moxel_reconciliation_report_headers_raw.txt`,
    /// 2005 bytes, sha256
    /// `c477882a48c0f27dbb8439de942c2ded6ef342c096a39a3aa2811c040f24fef3`. It
    /// is the native MOXCEL body of the `МакетЗаголовковОтчета` template of
    /// report `СверкаРасчетовСКонтрагентами` in 1С:Управление торговлей
    /// 11.5.27.75 (`1cv8.cf`), as produced by this project's compatible-MXL
    /// decoder.
    ///
    /// Its format table stores five records with member 40 set, and the
    /// platform publishes `<autoWidthCalculation>true</autoWidthCalculation>`
    /// for exactly those five, between the `width` (member 7) and the
    /// `widthWeightFactor` (member 41) each is written with.
    const RECONCILIATION_REPORT_HEADERS_RAW: &str =
        include_str!("../../../tests/fixtures/moxel_reconciliation_report_headers_raw.txt");

    #[test]
    fn formats_keep_source_font_slots_without_a_recognized_font_run() {
        let raw = concat!(
            r#"{8,1,12,{"ru","ru",0,1,"ru","Русский","Русский",0},{128,72},{0},"#,
            r#"1,2,1,0,0,1,0,{16,1,{1,1,{"","Name"}},0},"#,
            "{1,0,00000000-0000-0000-0000-000000000000,1,0,1},2,{512,48},{1,0}}"
        );
        for slot in [0, 3] {
            let body = raw.replace("{1,0}", &format!("{{1,{slot}}}"));
            let sheet =
                parse_moxel_spreadsheet_text(&body, &BTreeMap::new(), no_builtin_types).unwrap();
            assert!(sheet.fonts.is_empty());
            let xml = format_moxel_spreadsheet_xml(&sheet).unwrap();
            assert!(!xml.contains("<font "));
            assert!(xml.contains(&format!("<font>{slot}</font>")));
            assert!(xml.contains("<verticalAlignment>Bottom</verticalAlignment>"));
        }
    }

    #[test]
    fn counted_font_table_rejects_a_column_record_in_a_font_slot() {
        let raw = RECONCILIATION_REPORT_HEADERS_RAW.replacen(
            r#"{7,0,575,100,0,0,0,700,0,0,0,0,0,0,0,0,"Arial",1,100}"#,
            "{7,3,00000000-0000-0000-0000-000000000000,1,0,11}",
            1,
        );
        let Err(error) = try_parse_moxel_spreadsheet_text(&raw, &BTreeMap::new(), no_builtin_types)
        else {
            panic!("accepted a column record in the font table");
        };
        assert_eq!(error.code(), "mxl.decoder.font");
    }

    #[test]
    fn unresolved_styles_keep_the_original_format_slots_when_projection_is_impossible() {
        let style = "{7,2,0,{0,11111111-1111-1111-1111-111111111111},1,100}";
        let raw = RECONCILIATION_REPORT_HEADERS_RAW
            .replace(
                r#"{7,0,575,100,0,0,0,700,0,0,0,0,0,0,0,0,"Arial",1,100}"#,
                style,
            )
            .replace(
                r#"{7,0,575,120,0,0,0,700,0,0,0,0,0,0,0,0,"Arial",1,100}"#,
                style,
            );
        let sheet = parse_moxel_spreadsheet_text(&raw, &BTreeMap::new(), no_builtin_types).unwrap();
        assert!(sheet.fonts.is_empty());
        let xml = format_moxel_spreadsheet_xml(&sheet).unwrap();
        assert!(!xml.contains("<font "));
        assert!(xml.contains("<font>0</font>"));
        assert!(xml.contains("<font>1</font>"));

        let damaged = raw.replacen("{1097857,1,109,", "{1097857,2,109,", 1);
        let sheet =
            parse_moxel_spreadsheet_text(&damaged, &BTreeMap::new(), no_builtin_types).unwrap();
        let error = format_moxel_spreadsheet_xml(&sheet).unwrap_err();
        assert_eq!(error.code(), "mxl.writer.font");
    }

    #[test]
    fn malformed_font_cannot_shift_later_fonts_or_publish_a_dangling_slot() {
        for mask in [63, 575] {
            let raw = RECONCILIATION_REPORT_HEADERS_RAW.replacen(
                r#"{7,0,575,100,0,0,0,700,0,0,0,0,0,0,0,0,"Arial",1,100}"#,
                &format!(r#"{{7,0,{mask},100,0,0,0,700,0,0,0,0,0,0,0,0,"Arial",1,-1}}"#),
                1,
            );
            let Err(error) =
                try_parse_moxel_spreadsheet_text(&raw, &BTreeMap::new(), no_builtin_types)
            else {
                panic!("bad scale must reject the spreadsheet");
            };
            assert_eq!(error.code(), "mxl.decoder.font");
            assert!(error.to_string().contains(",1,-1}"));
        }
        let mut sheet = reconciliation_report_headers();
        sheet.fonts.clear();
        let error = format_moxel_spreadsheet_xml(&sheet).unwrap_err();
        assert_eq!(error.code(), "mxl.writer.font");
    }

    fn reconciliation_report_headers() -> MoxelSpreadsheet {
        parse_moxel_spreadsheet_text(
            RECONCILIATION_REPORT_HEADERS_RAW,
            &BTreeMap::new(),
            no_builtin_types,
        )
        .unwrap()
    }

    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/ut-chart-policy/explicit-english-zero-series/typed_projection_tests.rs"
    ));

    #[test]
    fn the_automatic_series_name_is_republished_only_where_the_host_does_it() {
        // Both conditions on the document hold (`automatic_names_apply`) and
        // the series never had its name changed, so this is exactly the case
        // the two УТ `ФинансовыйАнализ` templates are in. Windows republishes
        // the automatic name in English over the cache; macOS publishes the
        // cache the document stores.
        let series = MoxelChartSeries {
            id: 0,
            color: String::new(),
            line: MoxelChartLine { width: 0 },
            marker: "None",
            text: vec![MoxelLocalizedValue {
                lang: "ru".to_string(),
                content: "Сводная".to_string(),
            }],
            str_is_changed: false,
            is_expand: false,
            is_indicator: false,
            color_priority: false,
        };

        let mut stored = String::new();
        push_moxel_chart_series_text_xml_with_host(
            &mut stored,
            &series,
            true,
            MoxelChartSeriesAutomaticName::Stored,
        );
        assert!(stored.contains("Сводная"), "{stored}");
        assert!(!stored.contains("Pivot"), "{stored}");

        let mut republished = String::new();
        push_moxel_chart_series_text_xml_with_host(
            &mut republished,
            &series,
            true,
            MoxelChartSeriesAutomaticName::RepublishedInEnglish,
        );
        assert!(republished.contains("Pivot"), "{republished}");
        assert!(!republished.contains("Сводная"), "{republished}");

        // Outside the republishing case the cache is published on either host.
        for host in [
            MoxelChartSeriesAutomaticName::Stored,
            MoxelChartSeriesAutomaticName::RepublishedInEnglish,
        ] {
            let mut suppressed = String::new();
            push_moxel_chart_series_text_xml_with_host(&mut suppressed, &series, false, host);
            assert!(suppressed.contains("Сводная"), "{suppressed}");
            assert!(!suppressed.contains("Pivot"), "{suppressed}");
        }
    }

    #[test]
    fn member_forty_publishes_the_automatic_width_flag() {
        let xml = format_moxel_spreadsheet_xml(&reconciliation_report_headers()).unwrap();

        assert_eq!(
            xml.matches("<autoWidthCalculation>true</autoWidthCalculation>")
                .count(),
            5
        );
        assert!(xml.contains(
            "\t\t<width>264</width>\r\n\
\t\t<autoWidthCalculation>true</autoWidthCalculation>\r\n\
\t\t<widthWeightFactor>4</widthWeightFactor>\r\n"
        ));
        // A record that stores member 40 without a width keeps the flag.
        assert!(xml.contains(
            "\t<format>\r\n\
\t\t<autoWidthCalculation>true</autoWidthCalculation>\r\n\
\t\t<widthWeightFactor>2</widthWeightFactor>\r\n\
\t</format>\r\n"
        ));
    }

    /// The record is `{67108882,1,1,1}` - members 1, 4 and 26 - the drawing
    /// format of the `ПФ_MXL_КарточкаТорговогоПредложения` template of data
    /// processor `ТорговыеПредложения` in 1С:УТ 11.5.27.75. The platform
    /// publishes `<print>false</print>`, `<drawingBorder>1</drawingBorder>`
    /// and `<hyperLink>true</hyperLink>` for it, in that order.
    #[test]
    fn a_drawing_record_spends_member_four_on_the_print_flag() {
        let mut format = parse_moxel_format("{67108882,1,1,1}", &[], &[]).unwrap();
        assert_eq!(format.bottom_border, Some(1));
        assert_eq!(format.left_border, Some(1));

        normalize_moxel_drawing_format(&mut format);

        assert_eq!(format.print, Some(false));
        assert_eq!(format.drawing_border, Some(1));
        assert_eq!(format.hyper_link, Some(true));
        assert_eq!(format.bottom_border, None);
        assert_eq!(format.left_border, None);

        let spreadsheet = reconciliation_report_headers();
        let mut xml = String::new();
        push_moxel_format_body_xml(&mut xml, &spreadsheet, &format, None);
        assert_eq!(
            xml,
            "\t<format>\r\n\
\t\t<print>false</print>\r\n\
\t\t<drawingBorder>1</drawingBorder>\r\n\
\t\t<hyperLink>true</hyperLink>\r\n\
\t</format>\r\n"
        );
    }

    /// Member 3 of a drawing record is the four packed `drawingHave*Border`
    /// flags. Mask 2 is the corpus value that separates a single member: the
    /// platform publishes `top` alone for it.
    #[test]
    fn a_drawing_record_unpacks_member_three_into_four_flags() {
        let mut format = parse_moxel_format("{8,2}", &[], &[]).unwrap();
        assert_eq!(format.right_border, Some(2));

        normalize_moxel_drawing_format(&mut format);

        assert_eq!(format.drawing_have_borders, Some(2));
        assert_eq!(format.right_border, None);

        let spreadsheet = reconciliation_report_headers();
        let mut xml = String::new();
        push_moxel_format_body_xml(&mut xml, &spreadsheet, &format, None);
        assert_eq!(
            xml,
            "\t<format>\r\n\
\t\t<drawingHaveLeftBorder>false</drawingHaveLeftBorder>\r\n\
\t\t<drawingHaveTopBorder>true</drawingHaveTopBorder>\r\n\
\t\t<drawingHaveRightBorder>false</drawingHaveRightBorder>\r\n\
\t\t<drawingHaveBottomBorder>false</drawingHaveBottomBorder>\r\n\
\t</format>\r\n"
        );
    }

    /// The print-settings record of the `ШаблонЭтикетки_34х58_ИС` template of
    /// catalog `ШаблоныЭтикетокИЦенников` in 1С:УТ 11.5.27.75. Key 16 stores a
    /// decimal, which the whole-record `usize` reading refused - and with it
    /// all twenty members of `<printSettings>`.
    #[test]
    fn page_geometry_is_a_decimal_and_does_not_refuse_the_record() {
        const RAW: &str = "{\n{0,20,0,\n{\"N\",9},1,\n{\"N\",1},2,\n{\"N\",100},3,\n{\"N\",0},4,\n\
{\"N\",1},5,\n{\"N\",1},6,\n{\"N\",1000},7,\n{\"N\",1000},8,\n{\"N\",1000},9,\n{\"N\",1000},10,\n\
{\"N\",1000},11,\n{\"N\",1000},12,\n{\"N\",0},13,\n{\"N\",0},14,\n\
{\"S\",\"\\\\\\\\mars.solar.local\\\\PRN-D9-4R-PCL6\"},15,\n{\"N\",256},16,\n{\"N\",60.5},17,\n\
{\"N\",40},19,\n{\"N\",4},20,\n{\"N\",0}\n}\n}";

        let settings = parse_moxel_print_settings_field(RAW).unwrap();

        assert_eq!(settings.page_width.as_deref(), Some("60.5"));
        assert_eq!(settings.page_height.as_deref(), Some("40"));
        assert_eq!(settings.paper, Some(9));
        assert_eq!(settings.duplex_type, Some("UsePrinterSettings"));

        let mut xml = String::new();
        push_moxel_print_settings_xml(&mut xml, &settings);
        assert!(xml.contains("\t\t<pageWidth>60.5</pageWidth>\r\n"));
        assert!(xml.contains("\t\t<pageHeight>40</pageHeight>\r\n"));
    }

    /// The three language records the corpus stores, and the block the
    /// platform answers each with.
    #[test]
    fn the_language_block_follows_the_stored_record() {
        let named =
            parse_moxel_language_settings("{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0}")
                .unwrap();
        let empty = parse_moxel_language_settings("{\"\",\"\",0,0,0}").unwrap();
        let placeholder = parse_moxel_language_settings(
            "{\"#\",\"\",0,1,\"#\",\"Язык по умолчанию\",\"Язык по умолчанию\",0}",
        )
        .unwrap();

        let mut xml = String::new();
        push_moxel_language_settings_xml(&mut xml, Some(&named));
        assert_eq!(
            xml,
            "\t<languageSettings>\r\n\
\t\t<currentLanguage>ru</currentLanguage>\r\n\
\t\t<defaultLanguage>ru</defaultLanguage>\r\n\
\t\t<languageInfo>\r\n\
\t\t\t<id>ru</id>\r\n\
\t\t\t<code>Русский</code>\r\n\
\t\t\t<description>Русский</description>\r\n\
\t\t</languageInfo>\r\n\
\t</languageSettings>\r\n"
        );

        let mut xml = String::new();
        push_moxel_language_settings_xml(&mut xml, Some(&empty));
        assert_eq!(
            xml,
            "\t<languageSettings>\r\n\
\t\t<currentLanguage/>\r\n\
\t\t<defaultLanguage/>\r\n\
\t</languageSettings>\r\n"
        );

        let mut xml = String::new();
        push_moxel_language_settings_xml(&mut xml, Some(&placeholder));
        assert_eq!(xml, "");
    }

    /// Every standalone template stores the template-mode flag as 1, so the
    /// element stays; an embedded body that stores 0 loses it.
    #[test]
    fn the_template_mode_element_follows_its_stored_flag() {
        let spreadsheet = reconciliation_report_headers();
        assert!(spreadsheet.template_mode);
        assert!(
            format_moxel_spreadsheet_xml(&spreadsheet)
                .unwrap()
                .contains("<templateMode>true</templateMode>")
        );

        let cleared = RECONCILIATION_REPORT_HEADERS_RAW.replacen("},1,2,9,", "},0,2,9,", 1);
        assert_ne!(cleared, RECONCILIATION_REPORT_HEADERS_RAW);
        let spreadsheet =
            parse_moxel_spreadsheet_text(&cleared, &BTreeMap::new(), no_builtin_types).unwrap();
        assert!(!spreadsheet.template_mode);
        assert!(
            !format_moxel_spreadsheet_xml(&spreadsheet)
                .unwrap()
                .contains("<templateMode>")
        );
    }

    /// Fixture: `tests/fixtures/moxel_buyer_instruction_picture_parameter_raw.txt`,
    /// 796 bytes, sha256
    /// `9346fe2d6d05e3eb826cdddde70a069e73b65385796690314e5082112ae4a00e`. It is
    /// the native MOXCEL body of common template `ИнструкцияПокупателейMAXБПО`
    /// in 1С:Управление торговлей 11.5.27.75 (`1cv8.cf`), as produced by this
    /// project's compatible-MXL decoder. It is the smallest document of the
    /// corpus that carries a picture-parameter cell member, and its leading
    /// default-format record names a width the format pool does not already
    /// hold, so the platform materializes it as the pool's last entry.
    const BUYER_INSTRUCTION_RAW: &str =
        include_str!("../../../tests/fixtures/moxel_buyer_instruction_picture_parameter_raw.txt");

    #[test]
    fn picture_parameter_member_is_published_from_its_own_mask_bit() {
        let spreadsheet =
            parse_moxel_spreadsheet_text(BUYER_INSTRUCTION_RAW, &BTreeMap::new(), no_builtin_types)
                .unwrap();
        let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

        assert!(
            xml.contains("\t\t\t\t\t<pictureParameter>КартинкаИнструкции</pictureParameter>\r\n"),
            "{xml}"
        );
    }

    #[test]
    fn unmaterialized_default_format_is_appended_and_named() {
        let spreadsheet =
            parse_moxel_spreadsheet_text(BUYER_INSTRUCTION_RAW, &BTreeMap::new(), no_builtin_types)
                .unwrap();
        let xml = format_moxel_spreadsheet_xml(&spreadsheet).unwrap();

        assert_eq!(xml.matches("<format").count(), 2, "{xml}");
        assert!(
            xml.contains("\t<format>\r\n\t\t<width>72</width>\r\n\t</format>\r\n"),
            "{xml}"
        );
        assert!(
            xml.contains("\t<defaultFormatIndex>2</defaultFormatIndex>\r\n"),
            "{xml}"
        );
    }

    #[test]
    fn cell_mask_names_a_member_set_and_not_a_record_shape() {
        let picture_and_detail = parse_moxel_cell(
            "{88,3,\"Расшифровка\",\"Поставщик\",{1,1,{\"\",\"ПоставщикПредставление\"}},0}",
            0,
        )
        .unwrap();
        assert_eq!(
            picture_and_detail.detail_parameter.as_deref(),
            Some("Расшифровка")
        );
        assert_eq!(
            picture_and_detail.picture_parameter.as_deref(),
            Some("Поставщик")
        );
        assert_eq!(
            picture_and_detail.parameter.as_deref(),
            Some("ПоставщикПредставление")
        );

        let detail_value_and_detail_parameter = parse_moxel_cell(
            "{28,11,{\"#\",3031edd8-c3df-47b2-98ca-47f628d4ec18,{15}},\"Расшифровка\",{1,1,{\"\",\"Цена\"}},0}",
            0,
        )
        .unwrap();
        assert_eq!(
            detail_value_and_detail_parameter.detail_value,
            Some(MoxelCellValue::Reference(15))
        );
        assert_eq!(
            detail_value_and_detail_parameter
                .detail_parameter
                .as_deref(),
            Some("Расшифровка")
        );

        let value_only = parse_moxel_cell("{2,15,{\"N\",0}}", 0).unwrap();
        assert_eq!(
            value_only.value,
            Some(MoxelCellValue::Number("0".to_string()))
        );
        assert!(!value_only.empty_text && value_only.text.is_empty());

        let formatted = parse_moxel_cell(
            "{16,2,{1,1,{\"ru\",\"Код\"}},1,{1,{1,1,{\"ru\",\"Код\"}},1}}",
            0,
        )
        .unwrap();
        assert!(formatted.formatted_text);
        assert_eq!(
            formatted.text,
            vec![MoxelLocalizedValue {
                lang: "ru".to_string(),
                content: "Код".to_string(),
            }]
        );
    }

    #[test]
    fn cell_record_that_does_not_match_its_mask_is_refused() {
        // A member bit the reader does not know, and a field count that does
        // not match the mask, are both refusals rather than a shifted read.
        assert!(parse_moxel_cell("{128,3,\"Расшифровка\"}", 0).is_none());
        assert!(parse_moxel_cell("{8,3,\"Расшифровка\",\"Поставщик\"}", 0).is_none());
        // Two fields short of the mask is still a refusal.
        assert!(parse_moxel_cell("{16,2}", 0).is_none());
        // One field short is not: the trailing "formatted" flag is the
        // record's last member and a record may stop in front of it. This
        // assertion used to run the other way; ERP УХ 3.2.12.6 overturned it
        // (see `parse_moxel_cell`), and the shape below is what
        // `Catalog.ВариантыНаладки.Template.Палитра` stores in every one of
        // its cells -- native publishes them as plain `<tl>`.
        let flagless = parse_moxel_cell("{16,2,{1,1,{\"ru\",\"text\"}}}", 0)
            .expect("a text record without its trailing flag is a real record");
        assert!(!flagless.formatted_text);
        assert_eq!(
            flagless
                .text
                .iter()
                .map(|value| value.content.as_str())
                .collect::<Vec<_>>(),
            vec!["text"]
        );
    }

    /// A bilingual configuration declares one `v8:item` per configured
    /// language on a cell's text list, not one. Evidence (native ERP УХ
    /// 3.2.12.6, `Reports/РегламентированныйОтчетНДДУ/Templates/
    /// ФормаОтчета2022Кв4_Раздел2/Ext/Template.xml`): a `<tl>` cell declares
    /// `{1,2,{"ru",...},{"en",...}}` and the platform publishes both items in
    /// declaration order. The prior reader took only the first pair
    /// (`.skip(2).take(count).next()`), and the writer hard-coded
    /// `<v8:lang>ru</v8:lang>` for the single item it kept - together
    /// dropping every second-language cell text in a bilingual corpus.
    #[test]
    fn bilingual_cell_text_list_publishes_every_declared_language() {
        let cell = parse_moxel_cell(
            r#"{16,2,{1,2,{"ru","Добавить страницу"},{"en","Add page"}},0}"#,
            0,
        )
        .unwrap();
        assert_eq!(
            cell.text,
            vec![
                MoxelLocalizedValue {
                    lang: "ru".to_string(),
                    content: "Добавить страницу".to_string(),
                },
                MoxelLocalizedValue {
                    lang: "en".to_string(),
                    content: "Add page".to_string(),
                },
            ]
        );

        let row = MoxelRow {
            index: 0,
            index_to: None,
            format_index: 0,
            source_format_index: None,
            columns_id: None,
            cells: vec![cell],
        };
        let mut xml = String::new();
        push_moxel_row_xml(&mut xml, &row, &BTreeMap::new(), false).unwrap();
        assert_eq!(xml.matches("<v8:item>").count(), 2);
        assert!(xml.contains(
            "<v8:lang>ru</v8:lang>\r\n\t\t\t\t\t\t\t<v8:content>Добавить страницу</v8:content>"
        ));
        assert!(
            xml.contains(
                "<v8:lang>en</v8:lang>\r\n\t\t\t\t\t\t\t<v8:content>Add page</v8:content>"
            )
        );
    }

    #[test]
    fn typed_cell_members_publish_the_platform_spellings() {
        let mut xml = String::new();
        push_moxel_cell_value_xml(&mut xml, "v", &MoxelCellValue::Number("0".to_string())).unwrap();
        push_moxel_cell_value_xml(&mut xml, "v", &MoxelCellValue::Text(String::new())).unwrap();
        push_moxel_cell_value_xml(&mut xml, "v", &MoxelCellValue::Text("5".to_string())).unwrap();
        push_moxel_cell_value_xml(
            &mut xml,
            "v",
            &MoxelCellValue::DateTime("00010101000000".to_string()),
        )
        .unwrap();
        push_moxel_cell_value_xml(&mut xml, "d", &MoxelCellValue::Nil).unwrap();
        push_moxel_cell_value_xml(&mut xml, "d", &MoxelCellValue::Reference(15)).unwrap();

        assert_eq!(
            xml,
            "\t\t\t\t\t<v xsi:type=\"xs:decimal\">0</v>\r\n\
\t\t\t\t\t<v xsi:type=\"xs:string\"/>\r\n\
\t\t\t\t\t<v xsi:type=\"xs:string\">5</v>\r\n\
\t\t\t\t\t<v xsi:type=\"xs:dateTime\">0001-01-01T00:00:00</v>\r\n\
\t\t\t\t\t<d xsi:nil=\"true\"/>\r\n\
\t\t\t\t\t<r>15</r>\r\n"
        );
    }

    #[test]
    fn every_stored_web_colour_ordinal_resolves() {
        // The six ordinals the reader used to refuse; a refused palette slot
        // costs the document its whole palette, not just one colour.
        for (ordinal, name) in [
            ("6", "d3p1:Beige"),
            ("26", "d3p1:DarkGray"),
            ("42", "d3p1:DimGray"),
            ("86", "d3p1:MediumBlue"),
            ("87", "d3p1:MediumGray"),
            ("122", "d3p1:SaddleBrown"),
        ] {
            assert_eq!(parse_moxel_web_color(ordinal).as_deref(), Some(name));
        }
    }

    #[test]
    fn a_literal_palette_colour_is_never_renamed_to_a_style() {
        // Two stored RGB values used to be rewritten as style references.
        assert_eq!(
            parse_moxel_style_color("8765644").as_deref(),
            Some("#CCC085")
        );
        assert_eq!(
            parse_moxel_style_color("12971252").as_deref(),
            Some("#F4ECC5")
        );
    }

    #[test]
    fn raw_palette_provenance_precedes_compatibility_synthesis() {
        let fields = [
            "5",
            "{3,1,{0}}",
            "{3,1,{0}}",
            "{3,3,{-28}}",
            "{3,1,{0}}",
            "{3,4,{0}}",
        ];
        let resolved = parse_moxel_style_refs(&fields, &BTreeMap::new());
        assert_eq!(resolved[1].as_deref(), Some("style:FormTextColor"));

        let provenance = parse_moxel_raw_palette_provenance(&fields, &BTreeMap::new());
        assert_eq!(
            provenance.raw_slots,
            fields[1..]
                .iter()
                .map(|slot| (*slot).to_string())
                .collect::<Vec<_>>()
        );
        assert_eq!(provenance.raw_slots[1], "{3,1,{0}}");
    }

    #[test]
    fn remaps_leading_source_column_format_row_and_cell_refs() {
        let mut rows = vec![MoxelRow {
            index: 0,
            index_to: None,
            format_index: 5,
            source_format_index: Some(4),
            columns_id: None,
            cells: vec![MoxelCell {
                column_index: 0,
                format_index: 3,
                source_format_index: Some(2),
                text: Vec::new(),
                parameter: None,
                detail_parameter: None,
                note: None,
                formatted_text: false,
                picture_parameter: None,
                control: None,
                value: None,
                detail_value: None,
                empty_text: false,
            }],
        }];

        remap_moxel_leading_source_column_format_indices(&mut rows);

        assert_eq!(rows[0].format_index, 3);
        assert_eq!(rows[0].cells[0].format_index, 1);
    }

    #[test]
    fn drawing_pattern_color_uses_slot_thirteen_and_native_order() {
        let style_refs = vec![
            Some("style:FormBackColor".to_string()),
            Some("style:FormTextColor".to_string()),
            None,
            Some("style:ИтогиФонГруппы".to_string()),
        ];
        let raw = "{14370,0,3,0,255,0}";
        let mut format = parse_moxel_format(raw, &style_refs, &[]).unwrap();
        let pattern_color = parse_moxel_drawing_pattern_color(raw, &style_refs);
        normalize_moxel_drawing_format_with_pattern_color(
            &mut format,
            MoxelFormatRefKind::Drawing,
            pattern_color,
        );
        let spreadsheet = MoxelSpreadsheet {
            language_settings: None,
            template_mode: true,
            step_direction: None,
            column_count: 0,
            column_sets: Vec::new(),
            column_formats: Vec::new(),
            extra_formats: BTreeMap::new(),
            default_format_width: None,
            default_format_font: None,
            default_format: MoxelFormat::default(),
            formats: vec![format],
            source_formats: Vec::new(),
            rows: Vec::new(),
            vertical_groups: Vec::new(),
            horizontal_groups: Vec::new(),
            merges: Vec::new(),
            horizontal_unmerges: Vec::new(),
            vertical_unmerges: Vec::new(),
            page_breaks: MoxelPageBreaks::default(),
            named_items: Vec::new(),
            areas: Vec::new(),
            internal_sources: Vec::new(),
            first_use_pool: None,
            print_area: None,
            repeat_rows: None,
            group_header_colors: [None, None, None, None],
            print_settings: None,
            lines: Vec::new(),
            unresolved_font_styles: None,
            fonts: Vec::new(),
            drawings: Vec::new(),
            pictures: Vec::new(),
            header_footer_format_index: None,
            header_footer_slots: None,
            default_format_index: None,
            leading_default_format: None,
            source_format_map: None,
            value_types: Vec::new(),
            control_types: Vec::new(),
            mask_refs: Vec::new(),
            base_sheet: None,
            extension_method: None,
            height: 0,
        };
        let mut xml = String::new();
        push_moxel_format_xml(&mut xml, &spreadsheet, 1);

        assert_eq!(
            xml,
            "\t<format>\r\n\
\t\t<drawingBorder>0</drawingBorder>\r\n\
\t\t<borderColor>style:ИтогиФонГруппы</borderColor>\r\n\
\t\t<backColor>style:FormBackColor</backColor>\r\n\
\t\t<patternColor>style:FormBackColor</patternColor>\r\n\
\t\t<pattern>WithoutPattern</pattern>\r\n\
\t</format>\r\n"
        );
    }

    #[test]
    fn drawing_only_line_palette_does_not_emit_cell_lines() {
        let formats = vec![MoxelFormat {
            drawing_border: Some(0),
            ..MoxelFormat::default()
        }];
        let lines = parse_moxel_lines(&["{3,3,{-1}}", "{3,3,{-3}}"], &formats, true);

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].style, "None");
        assert_eq!(
            lines[0].raw_parents[0].line_entry_index, 0,
            "drawing-only normalization records the chosen raw source"
        );
        assert!(lines[0].transformations.iter().any(|transformation| {
            *transformation
                == MoxelLineTransformation::DrawingOnlySelectedSource { source_index: 0 }
        }));
        assert_eq!(
            lines[0].line_type,
            "v8ui:SpreadsheetDocumentDrawingLineType"
        );
        assert_eq!(lines[0].width, 1);
    }

    #[test]
    fn shifted_default_palette_keeps_raw_parents_and_reason() {
        let formats = vec![
            MoxelFormat {
                border: Some(0),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                border: Some(1),
                ..MoxelFormat::default()
            },
        ];
        let lines = parse_moxel_lines(&["{3,3,{-1}}", "{3,3,{-3}}"], &formats, true);

        assert!(lines.iter().any(|line| {
            line.transformations.iter().any(|transformation| {
                matches!(transformation, MoxelLineTransformation::DefaultShift { .. })
            }) && !line.raw_parents.is_empty()
        }));
    }

    #[test]
    fn post_normalizer_appends_to_existing_shift_chain() {
        let mut lines = vec![
            ResolvedMoxelLine {
                line: MoxelLine {
                    gap: false,
                    style: "Solid",
                    line_type: "v8ui:SpreadsheetDocumentCellLineType",
                    width: 1,
                },
                raw_parents: vec![MoxelRawLineParent {
                    raw_entry_index: 1,
                    line_entry_index: 0,
                    span_start: 0,
                    span_end: 0,
                }],
                transformations: vec![MoxelLineTransformation::DefaultShift { reason: "fixture" }],
                format_support: Vec::new(),
                ambiguous: false,
                fail_closed: false,
            },
            ResolvedMoxelLine {
                line: MoxelLine {
                    gap: false,
                    style: "Dotted",
                    line_type: "v8ui:SpreadsheetDocumentCellLineType",
                    width: 1,
                },
                raw_parents: vec![MoxelRawLineParent {
                    raw_entry_index: 2,
                    line_entry_index: 1,
                    span_start: 0,
                    span_end: 0,
                }],
                transformations: vec![MoxelLineTransformation::DefaultShift { reason: "fixture" }],
                format_support: Vec::new(),
                ambiguous: false,
                fail_closed: false,
            },
        ];
        let column_sets = vec![MoxelColumnSet {
            id: None,
            default_format_index: None,
            raw_default_format_index: 0,
            size: 0,
            columns: Vec::new(),
        }];
        let column_formats = vec![MoxelFormat::default(); 8];
        let mut formats = vec![MoxelFormat::default(); 50];
        for format in formats.iter_mut().skip(39).take(11) {
            format.back_color = Some("style:ReportHeaderBackColor".to_string());
            format.text_placement = Some("Wrap");
        }
        normalize_moxel_single_set_report_header_tail(
            &column_sets,
            &column_formats,
            &mut lines,
            &mut formats,
        );

        assert_eq!(lines[1].style, "Solid");
        assert_eq!(lines[1].width, 2);
        assert_eq!(lines[1].raw_parents[0].raw_entry_index, 2);
        assert!(matches!(
            lines[1].transformations.as_slice(),
            [
                MoxelLineTransformation::DefaultShift { .. },
                MoxelLineTransformation::PostNormalizer { .. }
            ]
        ));
    }

    #[test]
    fn ukd_default_palette_shift_preserves_provenance_through_report_header_normalizer() {
        // This is the two-entry palette used by UKD report headers: the raw
        // None/Solid palette is shifted into the final cell-line slots.
        let formats = vec![
            MoxelFormat {
                border: Some(0),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                right_border: Some(1),
                ..MoxelFormat::default()
            },
        ];
        let mut lines = parse_moxel_lines(&["{3,3,{-1}}", "{3,3,{-3}}"], &formats, true);

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].style, "Solid");
        assert_eq!(lines[0].line_type, "v8ui:SpreadsheetDocumentCellLineType");
        assert_eq!(lines[0].width, 1);
        assert_eq!(
            lines[0].raw_parents,
            vec![MoxelRawLineParent {
                raw_entry_index: 0,
                line_entry_index: 0,
                span_start: 0,
                span_end: "{3,3,{-1}}".len(),
            }]
        );
        assert_eq!(
            lines[0].transformations,
            vec![MoxelLineTransformation::DefaultShift {
                reason: "two-line default shift",
            }]
        );
        assert_eq!(
            lines[0].format_support,
            vec![MoxelLineFormatSupport {
                format_index: 0,
                border_slot: MoxelLineBorderSlot::Border,
            }]
        );

        assert_eq!(lines[1].style, "Dotted");
        assert_eq!(lines[1].line_type, "v8ui:SpreadsheetDocumentCellLineType");
        assert_eq!(lines[1].width, 1);
        assert_eq!(
            lines[1].raw_parents,
            vec![MoxelRawLineParent {
                raw_entry_index: 1,
                line_entry_index: 1,
                span_start: 0,
                span_end: "{3,3,{-3}}".len(),
            }]
        );
        assert_eq!(
            lines[1].transformations,
            vec![MoxelLineTransformation::DefaultShift {
                reason: "two-line default shift",
            }]
        );
        assert_eq!(
            lines[1].format_support,
            vec![MoxelLineFormatSupport {
                format_index: 1,
                border_slot: MoxelLineBorderSlot::Right,
            }]
        );

        // Exercise the real strict palette plus its indexed root override;
        // the normalizer must not depend on its former fixed slot layout.
        let strict_palette = [
            "4",
            "{3,3,{-1}}",
            "{3,3,{-3}}",
            "{3,0,{12971252}}",
            "{3,0,{12971252}}",
            "{1,2,{3,3,{-25}}}",
        ];
        let style_refs = parse_moxel_style_refs(&strict_palette, &BTreeMap::new());
        assert_eq!(
            style_refs,
            vec![
                Some("style:FormBackColor".to_string()),
                Some("style:FormTextColor".to_string()),
                // Slot 2 is what the indexed override names; slot 3 keeps the
                // literal the palette stores. The reader used to rewrite this
                // stored RGB as a style name, which is what the platform's own
                // output contradicts.
                Some("style:ReportHeaderBackColor".to_string()),
                Some("#F4ECC5".to_string()),
            ]
        );

        let column_sets = vec![MoxelColumnSet {
            id: None,
            default_format_index: None,
            raw_default_format_index: 0,
            size: 0,
            columns: Vec::new(),
        }];
        let column_formats = vec![MoxelFormat::default(); 8];
        let report_header_wrap = parse_moxel_format("{18432,2,3}", &style_refs, &[]).unwrap();
        let mut formats = vec![MoxelFormat::default(); 51];
        for format in formats.iter_mut().skip(38).take(13) {
            *format = report_header_wrap.clone();
        }
        normalize_moxel_single_set_report_header_tail(
            &column_sets,
            &column_formats,
            &mut lines,
            &mut formats,
        );

        assert_eq!(lines[0].style, "Solid");
        assert_eq!(lines[0].width, 1);
        assert_eq!(
            lines[0].transformations,
            vec![MoxelLineTransformation::DefaultShift {
                reason: "two-line default shift",
            }]
        );
        assert_eq!(lines[1].style, "Solid");
        assert_eq!(lines[1].width, 2);
        assert_eq!(
            formats[38].back_color.as_deref(),
            Some("style:ReportHeaderBackColor")
        );
        assert!(
            formats[39..50]
                .iter()
                .all(|format| format.back_color.as_deref() == Some("#F4ECC5"))
        );
        assert_eq!(
            formats[50].back_color.as_deref(),
            Some("style:ReportHeaderBackColor")
        );
        assert_eq!(
            lines[1].raw_parents,
            vec![MoxelRawLineParent {
                raw_entry_index: 1,
                line_entry_index: 1,
                span_start: 0,
                span_end: "{3,3,{-3}}".len(),
            }]
        );
        assert_eq!(
            lines[1].format_support,
            vec![MoxelLineFormatSupport {
                format_index: 1,
                border_slot: MoxelLineBorderSlot::Right,
            }]
        );
        assert_eq!(
            lines[1].transformations,
            vec![
                MoxelLineTransformation::DefaultShift {
                    reason: "two-line default shift",
                },
                MoxelLineTransformation::PostNormalizer {
                    reason: "Dotted/1 to Solid/2",
                },
            ]
        );

        struct Sink(std::cell::RefCell<Vec<MoxelLineTraceEvent>>);
        impl MoxelLineTraceSink for Sink {
            fn record_moxel_line(&self, event: MoxelLineTraceEvent) {
                self.0.borrow_mut().push(event);
            }
        }
        let sink = Sink(std::cell::RefCell::new(Vec::new()));
        trace_final_moxel_lines(&lines, Some(&sink));
        let events = sink.0.into_inner();

        // The event is a direct projection of the final carried state: no
        // value-based raw matching is permitted between these assertions.
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].output_line_index, 0);
        assert_eq!(events[0].raw_parents[0].raw_entry_index, 0);
        assert_eq!(events[0].format_support[0].border_slot, "border");
        assert_eq!(events[1].output_line_index, 1);
        assert_eq!(events[1].raw_parents[0].raw_entry_index, 1);
        assert_eq!(events[1].format_support[0].format_index, 1);
        assert_eq!(events[1].format_support[0].border_slot, "right");
        assert_eq!(events[1].final_style, "Solid");
        assert_eq!(events[1].final_width, 2);
        assert!(events.iter().all(|event| !event.final_gap));
        assert_eq!(
            events[1]
                .transformations
                .iter()
                .map(|transformation| transformation.kind)
                .collect::<Vec<_>>(),
            vec!["default_shift", "post_normalizer"]
        );
        assert!(
            events
                .iter()
                .all(|event| !event.ambiguous && !event.fail_closed)
        );
    }

    #[test]
    fn duplicate_raw_lines_stay_distinct_without_value_matching() {
        let formats = vec![
            MoxelFormat {
                border: Some(0),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                border: Some(1),
                ..MoxelFormat::default()
            },
        ];
        let source = "{8,{3,3,{-3}},{3,3,{-3}}}";
        // The root fields and their spans as the decoder reads them; the
        // spans are the ones `ibcmd_1c_text`'s
        // `split_1c_braced_fields_with_spans` gives.
        let fields = split_braced_bytes(source, 0).unwrap();
        let raw_spans = moxel_root_field_spans(source, &fields);
        let lines = parse_moxel_lines_with_raw_spans(&fields, &raw_spans, &formats, false);

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].raw_parents[0].raw_entry_index, 1);
        assert_eq!(lines[0].raw_parents[0].line_entry_index, 0);
        assert_eq!(lines[0].raw_parents[0].span_start, 3);
        assert_eq!(lines[0].raw_parents[0].span_end, 13);
        assert_eq!(lines[1].raw_parents[0].raw_entry_index, 2);
        assert_eq!(lines[1].raw_parents[0].line_entry_index, 1);
        assert_eq!(lines[1].raw_parents[0].span_start, 14);
        assert_eq!(lines[1].raw_parents[0].span_end, 24);
        assert!(!lines[0].ambiguous && !lines[1].ambiguous);
    }

    #[test]
    fn trace_reserves_before_materializing_and_stops_at_first_overflow() {
        use std::cell::{Cell, RefCell};

        struct BoundedSink {
            remaining: Cell<usize>,
            reserve_calls: Cell<usize>,
            events: RefCell<Vec<MoxelLineTraceEvent>>,
        }
        impl MoxelLineTraceSink for BoundedSink {
            fn try_reserve_event(&self) -> bool {
                self.reserve_calls.set(self.reserve_calls.get() + 1);
                let remaining = self.remaining.get();
                if remaining == 0 {
                    false
                } else {
                    self.remaining.set(remaining - 1);
                    true
                }
            }

            fn record_moxel_line(&self, event: MoxelLineTraceEvent) {
                self.events.borrow_mut().push(event);
            }
        }

        let line = ResolvedMoxelLine {
            line: MoxelLine {
                gap: false,
                style: "Solid",
                line_type: "v8ui:SpreadsheetDocumentCellLineType",
                width: 1,
            },
            // Large evidence would be cloned by `MoxelLineTraceEvent::from`;
            // it must remain untouched for entries after the rejected reserve.
            raw_parents: vec![MoxelRawLineParent {
                raw_entry_index: 0,
                line_entry_index: 0,
                span_start: 0,
                span_end: 1_000_000,
            }],
            transformations: Vec::new(),
            format_support: Vec::new(),
            ambiguous: false,
            fail_closed: false,
        };
        let sink = BoundedSink {
            remaining: Cell::new(1),
            reserve_calls: Cell::new(0),
            events: RefCell::new(Vec::new()),
        };
        trace_final_moxel_lines(
            &[
                line.clone(),
                line,
                ResolvedMoxelLine {
                    line: MoxelLine {
                        gap: false,
                        style: "Solid",
                        line_type: "v8ui:SpreadsheetDocumentCellLineType",
                        width: 1,
                    },
                    raw_parents: Vec::new(),
                    transformations: Vec::new(),
                    format_support: Vec::new(),
                    ambiguous: false,
                    fail_closed: false,
                },
            ],
            Some(&sink),
        );
        assert_eq!(sink.reserve_calls.get(), 2);
        assert_eq!(sink.events.borrow().len(), 1);
    }

    #[test]
    fn truncation_marks_survivors_without_reassigning_parents() {
        let formats = vec![MoxelFormat {
            border: Some(0),
            ..MoxelFormat::default()
        }];
        let lines = parse_moxel_lines(
            &["{3,3,{-1}}", "{3,3,{-3}}", "{3,3,{-10}}", "{3,3,{-3}}"],
            &formats,
            false,
        );

        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].raw_parents[0].line_entry_index, 0);
        assert!(lines.iter().all(|line| line.transformations.iter().any(
            |transformation| matches!(transformation, MoxelLineTransformation::Truncated { .. })
        )));
    }

    #[test]
    fn preserves_thin_dashed_default_palette_with_drawing_line() {
        let formats = vec![
            MoxelFormat {
                border: Some(0),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                bottom_border: Some(1),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                bottom_border: Some(2),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                drawing_border: Some(3),
                ..MoxelFormat::default()
            },
        ];
        let lines = parse_moxel_lines(
            &["4", "{3,3,{-1}}", "{3,3,{-3}}", "{3,2,{52}}", "{3,3,{-10}}"],
            &formats,
            true,
        );

        assert_eq!(
            lines
                .iter()
                .map(|line| (line.style, line.line_type, line.width))
                .collect::<Vec<_>>(),
            vec![
                ("ThinDashed", "v8ui:SpreadsheetDocumentCellLineType", 1),
                ("None", "v8ui:SpreadsheetDocumentCellLineType", 0),
                ("Solid", "v8ui:SpreadsheetDocumentCellLineType", 2),
                ("None", "v8ui:SpreadsheetDocumentDrawingLineType", 1),
            ]
        );
    }

    #[test]
    fn ignores_same_palette_sequence_outside_count_prefixed_table() {
        let formats = vec![
            MoxelFormat {
                border: Some(0),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                bottom_border: Some(1),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                bottom_border: Some(2),
                ..MoxelFormat::default()
            },
            MoxelFormat {
                drawing_border: Some(3),
                ..MoxelFormat::default()
            },
        ];
        let lines = parse_moxel_lines(
            &["0", "{3,3,{-1}}", "{3,3,{-3}}", "{3,2,{52}}", "{3,3,{-10}}"],
            &formats,
            true,
        );

        assert_eq!(
            lines
                .iter()
                .map(|line| (line.style, line.line_type, line.width))
                .collect::<Vec<_>>(),
            vec![
                ("Solid", "v8ui:SpreadsheetDocumentCellLineType", 1),
                ("None", "v8ui:SpreadsheetDocumentCellLineType", 1),
                ("Solid", "v8ui:SpreadsheetDocumentCellLineType", 2),
                ("None", "v8ui:SpreadsheetDocumentDrawingLineType", 1),
            ]
        );
    }

    #[test]
    fn preserves_explicit_terminal_picture_line_break() {
        assert_eq!(
            normalize_moxel_picture_payload("YWJj\r\ndef\r\n"),
            "YWJj\r\ndef\r\n"
        );
        assert_eq!(
            normalize_moxel_picture_payload("YWJj\r\r\ndef\r\r\n"),
            "YWJj\r\ndef\r\n"
        );
        assert_eq!(normalize_moxel_picture_payload("YWJj"), "YWJj");
        assert_eq!(normalize_moxel_picture_payload(""), "");
        assert_eq!(normalize_moxel_picture_payload("\r\n"), "");
    }
}

#[cfg(test)]
mod merge_order_tests {
    use super::*;

    fn values(merges: &[MoxelMerge]) -> Vec<([i32; 4], Option<String>)> {
        merges
            .iter()
            .map(|region| {
                (
                    [region.row, region.column, region.height, region.width],
                    region.columns_id.clone(),
                )
            })
            .collect()
    }

    #[test]
    fn stored_merges_follow_native_coordinate_order_and_uniqueness() {
        // The three stored controls correspond to the native row-order,
        // column-order and duplicate cases in corpus-stored-merge-rules.
        for (stored, expected) in [
            (
                "{3,{0,2,1,2},{3,0,4,0},{1,1,2,1}}",
                vec![[0, 3, 0, 1], [1, 1, 0, 1], [2, 0, 0, 1]],
            ),
            (
                "{3,{4,0,4,1},{0,0,0,1},{2,0,2,1}}",
                vec![[0, 0, 1, 0], [0, 2, 1, 0], [0, 4, 1, 0]],
            ),
            (
                "{4,{3,3,4,3},{0,0,1,0},{0,1,2,1},{0,0,1,0}}",
                vec![[0, 0, 0, 1], [1, 0, 0, 2], [3, 3, 0, 1]],
            ),
        ] {
            let (merges, horizontal, vertical) = parse_moxel_merge_regions(&[stored]);
            assert_eq!(
                values(&merges),
                expected
                    .into_iter()
                    .map(|value| (value, None))
                    .collect::<Vec<_>>(),
                "{stored}"
            );
            assert!(horizontal.is_empty());
            assert!(vertical.is_empty());
        }
    }

    #[test]
    fn stored_merges_keep_distinct_extents_columns_and_axis_phases() {
        let columns_a = "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa";
        let columns_b = "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb";
        let region = |[row, column, height, width]: [i32; 4], columns: Option<&str>| MoxelMerge {
            row,
            column,
            height,
            width,
            columns_id: columns.map(str::to_owned),
        };
        let mut merges = vec![
            region([-1, 8, 0, 1], Some(columns_a)),
            region([-1, 1, 0, 1], None),
            region([8, -1, 1, 0], None),
            region([2, -1, 1, 0], None),
            region([-1, -1, 0, 0], None),
            region([0, 0, 0, 2], Some(columns_a)),
            region([0, 0, 0, 1], Some(columns_a)),
            region([0, 0, 0, 2], Some(columns_a)),
            region([0, 0, 0, 2], Some(columns_b)),
            region([0, 0, 1, 2], Some(columns_a)),
        ];
        normalize_moxel_merge_order(&mut merges);
        assert_eq!(
            values(&merges),
            vec![
                ([0, 0, 0, 2], Some(columns_a.to_owned())),
                ([0, 0, 0, 1], Some(columns_a.to_owned())),
                ([0, 0, 0, 2], Some(columns_b.to_owned())),
                ([0, 0, 1, 2], Some(columns_a.to_owned())),
                ([-1, 8, 0, 1], Some(columns_a.to_owned())),
                ([-1, 1, 0, 1], None),
                ([8, -1, 1, 0], None),
                ([2, -1, 1, 0], None),
                ([-1, -1, 0, 0], None),
            ]
        );
    }
}
