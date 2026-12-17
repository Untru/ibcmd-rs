//! Profile-gated base-free codec for SpreadsheetDocument (MOXCEL/MXL) bodies.

use std::error::Error;
use std::fmt::{self, Display, Formatter};

use ibcmd_core::artifact::ProfileId;
use ibcmd_core::profile::EffectiveProfile;

use super::{BodyProfileError, SelectedBodyProfile};
use crate::compiler::families::native::{
    NativeError, exact_token, inflate, outline, outline_source, outline_without_bom, required_list,
    required_token,
};
pub use ibcmd_schema::common_resource::SpreadsheetTemplate;

const LAYOUT_KEY: &str = "bootstrap.body.mxl.layout";
const LAYOUT: &str = "moxel-v8-raw-deflate-v1";
const UTF8_BOM: &[u8] = b"\xef\xbb\xbf";
const ROOT_PREFIX: &[u8] = b"{8,";
const MAX_COLUMNS: usize = 1_000_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MxlCodecProfile(SelectedBodyProfile);

impl MxlCodecProfile {
    pub fn from_effective(profile: &EffectiveProfile) -> Result<Self, BodyProfileError> {
        SelectedBodyProfile::from_effective(profile, LAYOUT_KEY, LAYOUT).map(Self)
    }

    pub const fn profile_id(&self) -> &ProfileId {
        self.0.profile_id()
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    #[doc(hidden)]
    pub fn fixture() -> Self {
        Self(SelectedBodyProfile::fixture("platform-8.3.27.1989"))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MxlBody {
    plain: String,
    body_start: usize,
    declared_columns: usize,
    native_fields: usize,
}

impl MxlBody {
    pub fn plaintext(&self) -> &[u8] {
        self.plain.as_bytes()
    }

    pub fn native_body_text(&self) -> &str {
        &self.plain[self.body_start..]
    }

    pub const fn declared_columns(&self) -> usize {
        self.declared_columns
    }

    pub const fn native_fields(&self) -> usize {
        self.native_fields
    }
}

pub fn decode_mxl(profile: &MxlCodecProfile, blob: &[u8]) -> Result<MxlBody, MxlCodecError> {
    let _ = profile;
    decode_strict(blob)
}

/// Bounded reader for retained native rows and older unit fixtures. The
/// standalone profile decoder above additionally requires the exact evidenced
/// binary header and canonical trailer.
#[doc(hidden)]
pub fn decode_compatible_mxl(blob: &[u8]) -> Result<MxlBody, MxlCodecError> {
    decode(blob, false)
}

/// Decode a retained `Config_inflated` MOXCEL payload.  It shares the exact
/// signature, framing and body-shape checks of the compatible blob decoder;
/// only the outer deflate layer has already been removed by the dump reader.
#[doc(hidden)]
pub fn decode_inflated_compatible_mxl(plain: &[u8]) -> Result<MxlBody, MxlCodecError> {
    decode_plain(plain.to_vec(), Layout::InflatedCompatible)
}

fn decode_strict(blob: &[u8]) -> Result<MxlBody, MxlCodecError> {
    decode(blob, true)
}

/// Read the strictly framed body produced by the existing MXL compiler.
#[doc(hidden)]
pub fn decode_evidenced_mxl(blob: &[u8]) -> Result<MxlBody, MxlCodecError> {
    decode_strict(blob)
}

fn decode(blob: &[u8], strict: bool) -> Result<MxlBody, MxlCodecError> {
    let plain = inflate(blob)?;
    decode_plain(
        plain,
        if strict {
            Layout::Strict
        } else {
            Layout::Compatible
        },
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layout {
    Compatible,
    InflatedCompatible,
    Strict,
    Publication,
}

/// Validate one already fully inflated ordinary source row. The storage
/// reader is responsible for checking the complete raw-deflate stream.
pub fn verify_publication(plain: Vec<u8>) -> Result<(), MxlCodecError> {
    decode_plain(plain, Layout::Publication).map(|_| ())
}

fn decode_plain(plain: Vec<u8>, layout: Layout) -> Result<MxlBody, MxlCodecError> {
    let strict = matches!(layout, Layout::Strict | Layout::Publication);
    if !plain.starts_with(SpreadsheetTemplate::SIGNATURE) {
        return Err(MxlCodecError::UnsupportedLayout(
            "missing MOXCEL signature".to_string(),
        ));
    }

    // Only full publication may preserve an evidenced legacy envelope.
    // Never infer an older revision from a missing or malformed trailer.
    let legacy = if layout == Layout::Publication {
        if plain.starts_with(SpreadsheetTemplate::REVISION_ONE_HEADER) {
            Some("1")
        } else if plain.starts_with(SpreadsheetTemplate::LEGACY_HEADER) {
            Some("6")
        } else {
            None
        }
    } else {
        None
    };
    let body_start = if layout != Layout::Compatible {
        if legacy.is_none() && !plain.starts_with(SpreadsheetTemplate::HEADER) {
            return Err(MxlCodecError::UnsupportedLayout(
                "unknown MOXCEL binary header".to_string(),
            ));
        }
        let bom_start = SpreadsheetTemplate::HEADER.len();
        if plain.get(bom_start..bom_start + UTF8_BOM.len()) != Some(UTF8_BOM) {
            return Err(MxlCodecError::UnsupportedLayout(
                "MOXCEL native body has no UTF-8 BOM".to_string(),
            ));
        }
        bom_start + UTF8_BOM.len()
    } else {
        find_bytes(&plain, ROOT_PREFIX).ok_or_else(|| {
            MxlCodecError::UnsupportedLayout("MOXCEL marker-8 root is absent".to_string())
        })?
    };

    // The envelope only needs the head and trailer. Its nested syntax is
    // checked the way the full parse checks it without building the
    // tree of the rest.
    let head = SpreadsheetTemplate::HEAD;
    let tail = SpreadsheetTemplate::TRAILER.len();
    let native = match layout {
        Layout::Publication => {
            outline_source(&plain[SpreadsheetTemplate::HEADER.len()..], head, tail)?
        }
        Layout::Strict => outline(&plain[SpreadsheetTemplate::HEADER.len()..], head, tail)?,
        _ => outline_without_bom(&plain[body_start..], head, tail)?,
    };
    let Some(field_count) = native.len else {
        return Err(NativeError::Shape {
            field: "MOXCEL root",
        }
        .into());
    };
    if field_count < 8 {
        return Err(MxlCodecError::InvalidShape(
            "MOXCEL marker-8 root is too short".to_string(),
        ));
    }
    let fields = &native.head;
    exact_token(
        &fields[SpreadsheetTemplate::ROOT_MARKER],
        "8",
        "MOXCEL root marker",
    )?;
    exact_token(
        &fields[SpreadsheetTemplate::ROOT_VERSION],
        "1",
        "MOXCEL root version",
    )?;
    let root_revision = required_token(
        &fields[SpreadsheetTemplate::REVISION],
        "MOXCEL column count",
    )?
    .parse::<usize>()
    .map_err(|_| MxlCodecError::InvalidShape("invalid MOXCEL column count".to_string()))?;
    let declared_columns = root_revision
        .checked_add(1)
        .ok_or_else(|| MxlCodecError::InvalidShape("MOXCEL column count overflow".to_string()))?;
    if declared_columns > MAX_COLUMNS {
        return Err(MxlCodecError::LimitExceeded("MOXCEL column count"));
    }
    // `{current, default, 0, count, (id, code, description) * count, 0}`: the
    // record declares its own member count at position 3, so the shape check
    // has to read that declared count rather than assume a single language
    // (evidence: ERP UH `Web_Service`, two spreadsheets carry a two-language
    // record - `ru` and `en` - at 11 fields, `count=2`, still `count*3+5`).
    //
    // The older root revision `8` (`{8,1,8,…}`) stores the same record
    // without its closing `0` (`{"ru","ru",1,1,"ru","Русский","Русский"}`,
    // `count*3+4`). Two real configurations carry 87 such spreadsheets each;
    // read with the closing member absent, 75 of one's 87 come out
    // byte-identical to the platform's own dump. Revision `9` stores it the
    // same way: 21 and 24 spreadsheets of the same two configurations, 19 of
    // the first's 21 byte-identical read so. Revision `6` too: 49
    // spreadsheets of ЗУП 3.1.18, 20 of them byte-identical read so.
    // Revision `1` (`{8,1,1,…}` from 8.1/8.2-era templates, proven on native
    // 8.3.27.2214) stores the same shortened language record without closing `0`.
    let language = required_list(
        &fields[SpreadsheetTemplate::LANGUAGE],
        "MOXCEL language descriptor",
    )?;
    let short_language_record = matches!(root_revision, 1 | 6 | 8 | 9);
    let language_shape_ok = language.len() >= 5
        && required_token(
            &language[SpreadsheetTemplate::LANGUAGE_COUNT],
            "MOXCEL language count",
        )
        .ok()
        .and_then(|token| token.parse::<usize>().ok())
        .is_some_and(|count| {
            count <= 64
                && ((legacy.is_none() && language.len() == count * 3 + 5)
                    || (short_language_record && language.len() == count * 3 + 4))
        });
    let revision_one_types = matches!(
        language,
        [current, default, flag, _, entries @ ..]
            if current.as_text().is_some()
                && default.as_text().is_some()
                && flag.as_token() == Some(SpreadsheetTemplate::REVISION_ONE_LANGUAGE_FLAG)
                && entries.iter().all(|entry| entry.as_text().is_some())
    );
    if !language_shape_ok || (legacy == Some("1") && !revision_one_types) {
        return Err(MxlCodecError::InvalidShape(
            "MOXCEL language descriptor has an unknown layout".to_string(),
        ));
    }
    if let Some(revision) = legacy {
        exact_token(
            &fields[SpreadsheetTemplate::REVISION],
            revision,
            "MOXCEL legacy revision",
        )?;
    } else if strict {
        // Every stored spreadsheet row of both corpora (14 046 ERP УХ, 61
        // БСП) opens `{8,1,12,`: the third member is a constant of the
        // format, not a column count.
        exact_token(
            &fields[SpreadsheetTemplate::REVISION],
            "12",
            "MOXCEL root revision",
        )?;
        // The platform closes every body with a 6-field trailer:
        // - standard: `…,0,0,<ext_method>,0,0,0}` (where `<ext_method>` is `1` Merge or `0` Replace)
        // - extended template with `<baseSheet>`: `…,0,1,<baseSheet_root>,<ext_method>,0,0,0}`,
        //   whose last 6 fields are `1,<baseSheet_root>,<ext_method>,0,0,0`.
        let tail = Some(native.tail.as_slice())
            .filter(|tail| tail.len() == SpreadsheetTemplate::TRAILER.len())
            .ok_or_else(|| MxlCodecError::InvalidShape("MOXCEL root has no trailer".to_string()))?;
        let tail_end_ok = tail[2]
            .as_token()
            .is_some_and(SpreadsheetTemplate::is_valid_extension_method_token)
            && tail[3..]
                .iter()
                .zip(SpreadsheetTemplate::TRAILER_SUFFIX)
                .all(|(field, expected)| field.as_token() == Some(expected));
        let base_sheet_ok = match tail[0].as_token() {
            Some(token) if token == SpreadsheetTemplate::BASE_SHEET_ABSENT => {
                tail[1].as_token() == Some(SpreadsheetTemplate::BASE_SHEET_ABSENT)
            }
            Some(token) if token == SpreadsheetTemplate::BASE_SHEET_PRESENT => {
                required_list(&tail[1], "MOXCEL baseSheet")
                    .ok()
                    .and_then(|list| list.first())
                    .and_then(|first| first.as_token())
                    == Some(SpreadsheetTemplate::ROOT_MARKER_TOKEN)
            }
            _ => false,
        };
        if !tail_end_ok || !base_sheet_ok {
            return Err(MxlCodecError::InvalidShape(
                "native value has invalid MOXCEL trailer shape".to_string(),
            ));
        }
    }

    let plain = String::from_utf8(plain)
        .map_err(|_| MxlCodecError::InvalidShape("MOXCEL body is not UTF-8".to_string()))?;
    if layout == Layout::Publication {
        let text = &plain[body_start..];
        if !text.as_bytes().starts_with(ROOT_PREFIX) || document_sections(text, legacy).is_none() {
            return Err(MxlCodecError::InvalidShape(
                "invalid MOXCEL document sections".to_string(),
            ));
        }
    }
    Ok(MxlBody {
        plain,
        body_start,
        declared_columns,
        native_fields: field_count,
    })
}

/// Walk the stored document root after the generic grammar has
/// checked the complete input. Keep records borrowed: counts from the
/// document never determine allocations or unchecked offsets.
struct Fields<'a>(&'a str);

impl<'a> Fields<'a> {
    fn new(record: &'a str) -> Option<Self> {
        Some(Self(
            record
                .trim()
                .strip_prefix('{')?
                .strip_suffix('}')?
                .trim_start(),
        ))
    }

    fn take(&mut self) -> Option<&'a str> {
        let end = if self.0.starts_with('"') {
            // Quoted parameter names may contain commas and doubled quotes.
            let mut pos = 1;
            loop {
                pos += self.0.get(pos..)?.find('"')? + 1;
                if self.0.as_bytes().get(pos) != Some(&b'"') {
                    break pos;
                }
                pos += 1;
            }
        } else if self.0.starts_with('{') {
            ibcmd_1c_text::scan_1c_braced_value(self.0, 0)?
        } else {
            self.0.find(',').unwrap_or(self.0.len())
        };
        let (value, rest) = self.0.split_at(end);
        let rest = rest.trim_start();
        self.0 = if rest.is_empty() {
            rest
        } else {
            let next = rest.strip_prefix(',')?.trim_start();
            if next.is_empty() {
                return None;
            }
            next
        };
        (!value.is_empty()).then(|| value.trim_end())
    }

    fn record(&mut self) -> Option<Self> {
        let record = Self::new(self.take()?)?;
        (!record.0.is_empty()).then_some(record)
    }

    fn number(&mut self) -> Option<usize> {
        self.take()?.parse().ok()
    }

    fn exact(&mut self, expected: &str) -> Option<()> {
        (self.take()? == expected).then_some(())
    }

    fn counted(&mut self, mut read: impl FnMut(&mut Self) -> Option<()>) -> Option<()> {
        let count = self.number()?;
        if count > self.0.len() {
            return None;
        }
        for _ in 0..count {
            read(self)?;
        }
        Some(())
    }

    /// Count key/value pairs using the quote-aware scanner. Item names
    /// and palette style records can themselves contain commas.
    fn pairs(&mut self) -> Option<()> {
        let mut declared = None;
        let mut members = 0usize;
        ibcmd_1c_text::for_each_1c_braced_field(self.take()?, 0, |value, _| {
            let value = value.trim();
            if declared.is_none() {
                declared = value
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_mul(SpreadsheetTemplate::PAIR_WIDTH));
                return declared.is_some();
            }
            members += 1;
            !value.is_empty() && declared.is_some_and(|limit| members <= limit)
        })?;
        (declared == Some(members)).then_some(())
    }

    fn done(&self) -> Option<()> {
        self.0.is_empty().then_some(())
    }
}

fn localized(mut data: Fields<'_>) -> Option<()> {
    data.exact("1")?;
    data.counted(|values| {
        let mut entry = values.record()?;
        quoted(entry.take()?)?;
        quoted(entry.take()?)?;
        entry.done()
    })?;
    data.done()
}

fn quoted(value: &str) -> Option<()> {
    value.strip_prefix('"')?.strip_suffix('"').map(|_| ())
}

fn cell(mut data: Fields<'_>, header: bool) -> Option<()> {
    use SpreadsheetTemplate as S;
    let mask = data.number()?;
    let allowed = if header { S::TEXT } else { S::CELL_MASK };
    if mask & !allowed != 0 {
        return None;
    }
    data.number()?.checked_add(1)?;
    let has = |flag| mask & flag != 0;
    if has(S::CONTROL) {
        data.exact("1")?;
        data.record()?;
    }
    for flag in [S::VALUE, S::DETAIL] {
        if has(flag) {
            data.record()?;
        }
    }
    for flag in [S::DETAIL_PARAMETER, S::PICTURE_PARAMETER] {
        if has(flag) {
            quoted(data.take()?)?;
        }
    }
    if has(S::TEXT) {
        localized(data.record()?)?;
    }
    if has(S::NOTE) {
        localized(data.record()?)?;
        data.exact("1")?;
        data.record()?;
    }
    if has(S::TEXT) && ibcmd_1c_text::parse_1c_bool_field(Some(data.take()?))? {
        let mut formatted = data.record()?;
        formatted.exact("1")?;
        localized(formatted.record()?)?;
        formatted.exact("1")?;
        formatted.done()?;
    }
    data.done()
}

fn printer(mut wrapper: Fields<'_>) -> Option<()> {
    let mut settings = wrapper.record()?;
    wrapper.done()?;
    settings.exact("0")?;
    let mut keys = std::collections::BTreeSet::new();
    settings.counted(|item| {
        let key = item.number()?;
        if !keys.insert(key) {
            return None;
        }
        let mut value = item.record()?;
        let tag = value.take()?;
        let content = value.take()?;
        value.done()?;
        SpreadsheetTemplate::printer_value(key, tag, content).then_some(())
    })?;
    settings.done()
}

fn revision_one_print(fields: &mut Fields<'_>) -> Option<()> {
    use SpreadsheetTemplate as S;
    let mut area = fields.record()?;
    // The exporter locates repeat rows and group/header colour slots only
    // after the empty print area measured in the revision-1 archive.
    for expected in S::REVISION_ONE_PRINT_AREA {
        area.exact(expected)?;
    }
    area.done()?;
    for index in 0..S::PRINT_SCALARS {
        if index < S::PRINT_FIXED_ZEROES.start {
            fields.take()?.parse::<i32>().ok()?;
        } else if S::PRINT_FIXED_ZEROES.contains(&index) {
            fields.exact("0")?;
        } else {
            fields.number()?;
        }
    }
    Some(())
}

fn columns(fields: &mut Fields<'_>, default: bool) -> Option<String> {
    let mut set = fields.record()?;
    set.number()?;
    set.number()?.checked_add(1)?;
    let id = set.take()?;
    if !ibcmd_1c_text::is_uuid_like_ascii(id.as_bytes())
        || default != ibcmd_1c_text::parse_non_zero_uuid(id).is_none()
    {
        return None;
    }
    set.counted(|s| {
        s.take()?.parse::<i64>().ok()?;
        s.number()?.checked_add(1)?;
        Some(())
    })?;
    set.done()?;
    Some(id.to_ascii_lowercase())
}

/// The row, column, drawing, group and style tables are adjacent counted
/// runs, not individually wrapped lists. Require every boundary including
/// the final trailer; a well-formed prefix and trailer alone are insufficient.
fn document_sections(text: &str, legacy: Option<&str>) -> Option<()> {
    document_sections_depth(text, legacy, true)
}

fn document_sections_depth(text: &str, legacy: Option<&str>, allow_base_sheet: bool) -> Option<()> {
    let mut fields = Fields::new(text)?;
    for _ in 0..SpreadsheetTemplate::HEAD {
        fields.take()?;
    }
    fields.record()?.number()?; // default format mask
    let mut lines = fields.record()?;
    lines.counted(|row| {
        row.exact("1")?;
        row.record()?;
        row.exact("0")
    })?;
    lines.done()?;
    fields.exact("0")?;
    for _ in 0..SpreadsheetTemplate::HEADER_FOOTERS {
        cell(fields.record()?, true)?;
    }
    ibcmd_1c_text::parse_1c_bool_field(Some(fields.take()?))?; // template mode
    fields.number()?; // step direction
    fields.counted(|row| {
        row.number()?;
        row.number()?.checked_add(1)?;
        row.counted(|entry| {
            entry.number()?;
            cell(entry.record()?, false)
        })
    })?;
    columns(&mut fields, true)?;
    fields.number()?; // height
    let mut sets = std::collections::BTreeSet::new();
    fields.counted(|source| sets.insert(columns(source, false)?).then_some(()))?;
    fields.counted(|binding| {
        binding.number()?;
        (binding.number()? < sets.len()).then_some(())
    })?;
    fields.number()?; // last drawing ID
    fields.counted(|drawing| drawing.record().map(|_| ()))?;
    for _ in 0..SpreadsheetTemplate::AXES {
        fields.counted(|group| {
            group.record()?;
            group.exact("-1")
        })?;
    }
    fields.counted(|page| page.number().map(|_| ()))?;
    fields.counted(|page| {
        page.number()?;
        page.exact("-1")
    })?;
    for _ in 0..SpreadsheetTemplate::MERGE_TABLES {
        let mut merges = fields.record()?;
        merges.counted(|region| region.record().map(|_| ()))?;
        merges.done()?;
    }
    fields.pairs()?; // named items
    fields.exact("\"\"")?;
    printer(fields.record()?)?;
    if legacy == Some("1") {
        revision_one_print(&mut fields)?;
    } else {
        fields.record()?.number()?; // print area
        for _ in 0..SpreadsheetTemplate::PRINT_SCALARS {
            fields.take()?.parse::<i64>().ok()?;
        }
    }
    for _ in 0..SpreadsheetTemplate::STYLE_TABLES {
        fields.counted(|table| table.record().map(|_| ()))?;
    }
    // Revision 1 ends here, before the print layout and palette overrides
    // introduced in later revisions. Both scalars are mandatory.
    if legacy == Some("1") {
        for expected in SpreadsheetTemplate::REVISION_ONE_TRAILER {
            fields.exact(expected)?;
        }
        return fields.done();
    }
    for expected in SpreadsheetTemplate::FIXED_PRINT_FIELDS {
        fields.exact(expected)?;
    }
    let (version, width) = if legacy.is_some() {
        SpreadsheetTemplate::LEGACY_PRINT
    } else {
        SpreadsheetTemplate::CURRENT_PRINT
    };
    let print = ibcmd_1c_text::split_1c_braced_fields_bounded(fields.take()?, 0, width)?;
    if print.len() != width || print.first().copied() != Some(version) {
        return None;
    }
    fields.pairs()?; // palette overrides
    fields.counted(|mask| mask.record().map(|_| ()))?;
    if legacy.is_some() {
        return fields.done();
    }
    fields.exact(SpreadsheetTemplate::TRAILER_PREFIX_SCALAR)?;
    let has_base_sheet = fields.take()?;
    if has_base_sheet == SpreadsheetTemplate::BASE_SHEET_PRESENT {
        if !allow_base_sheet {
            return None;
        }
        let base_sheet = fields.take()?;
        document_sections_depth(base_sheet, None, false)?;
    } else if has_base_sheet != SpreadsheetTemplate::BASE_SHEET_ABSENT {
        return None;
    }
    if !SpreadsheetTemplate::is_valid_extension_method_token(fields.take()?) {
        return None;
    }
    for expected in SpreadsheetTemplate::TRAILER_SUFFIX {
        fields.exact(expected)?;
    }
    fields.done()
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MxlCodecError {
    Profile(BodyProfileError),
    Native(String),
    Source(String),
    UnsupportedLayout(String),
    InvalidShape(String),
    LimitExceeded(&'static str),
}

impl Display for MxlCodecError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Profile(source) => Display::fmt(source, formatter),
            Self::Native(reason) => write!(formatter, "native MXL codec rejected data: {reason}"),
            Self::Source(reason) => write!(formatter, "MXL source cannot be compiled: {reason}"),
            Self::UnsupportedLayout(reason) => {
                write!(formatter, "unsupported MXL body layout: {reason}")
            }
            Self::InvalidShape(reason) => write!(formatter, "invalid MXL body: {reason}"),
            Self::LimitExceeded(field) => write!(formatter, "{field} exceeds the standalone limit"),
        }
    }
}

impl Error for MxlCodecError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Profile(source) => Some(source),
            _ => None,
        }
    }
}

impl From<BodyProfileError> for MxlCodecError {
    fn from(source: BodyProfileError) -> Self {
        Self::Profile(source)
    }
}

impl From<NativeError> for MxlCodecError {
    fn from(source: NativeError) -> Self {
        Self::Native(source.to_string())
    }
}
