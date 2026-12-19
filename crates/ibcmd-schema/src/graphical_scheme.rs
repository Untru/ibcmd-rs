//! Native body shared by graphical templates and business-process flowcharts.

pub const XML_ROOT: &str = "GraphicalSchema";

pub const BODY_MARKER: &str = "5";
pub const SCHEME: usize = 1;
pub const ITEM_COUNT: usize = 2;
pub const FIRST_ITEM: usize = 3;
pub const ITEM_FIELDS: usize = 2;
pub const LAST_ITEM_TYPE: u8 = 10;

pub const SCHEME_MARKER: &str = "1";
pub const HORIZONTAL_GRID_STEP: usize = 3;
pub const VERTICAL_GRID_STEP: usize = 4;
pub const GRID_STEPS: [(&str, usize); 2] = [
    ("GridHorizontalStep", HORIZONTAL_GRID_STEP),
    ("GridVerticalStep", VERTICAL_GRID_STEP),
];

pub fn item_counter_index(items: usize) -> Option<usize> {
    items.checked_mul(ITEM_FIELDS)?.checked_add(FIRST_ITEM)
}

pub fn has_native_body_start(plain: &[u8]) -> bool {
    plain
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(plain)
        .starts_with(b"{")
}

/// The deepest value in a decoration is the inline picture atom. A style
/// colour or translated tooltip has the same depth within its decorations.
pub const GRAPHICAL_VALUE_DEPTH: usize = 7;
pub const PRINT_REQUIRED: &[i64] = &[6, 7, 8, 9, 13, 16];
pub const PRINT_PAIR_FIELDS: usize = 2;
pub const PRINT_PAPER: i64 = 0;
pub const PRINT_ORIENTATION: i64 = 1;
pub const PRINT_COLLATE: i64 = 3;
pub const PRINT_COPIES: i64 = 4;
pub const PRINT_TOP_MARGIN: i64 = 6;
pub const PRINT_LEFT_MARGIN: i64 = 7;
pub const PRINT_BOTTOM_MARGIN: i64 = 8;
pub const PRINT_RIGHT_MARGIN: i64 = 9;
pub const PRINT_MONOCHROME: i64 = 13;
pub const PRINT_PAPER_SOURCE: i64 = 15;
pub const PRINT_FIT: i64 = 16;
pub const PORTRAIT: i64 = 1;
pub const LANDSCAPE: i64 = 2;
pub const PAGE_ORIENTATIONS: &[(&str, i64)] = &[("Portrait", PORTRAIT), ("Landscape", LANDSCAPE)];
pub const FIT_PAGE_AUTO: i64 = 0;
pub const FIT_PAGE_AUTO_NAME: &str = "Auto";

pub fn page_orientation_name(code: i64) -> Option<&'static str> {
    PAGE_ORIENTATIONS
        .iter()
        .find_map(|&(name, value)| (value == code).then_some(name))
}

pub const ITEM_BASE_VERSION: i64 = 4;
pub const DECORATION: i64 = 0;
pub const DECORATION_VERSION: i64 = 2;
pub const DECORATION_GEOMETRY_VERSION: i64 = 6;
pub const STYLE_LEGACY_VERSION: i64 = 6;
pub const STYLE_LEGACY_FIELDS: usize = 13;
pub const STYLE_VERSION: i64 = 7;
pub const STYLE_FIELDS: usize = 14;
pub const STYLE_GROUP_NUMBER: usize = 12;
pub const STYLE_RESERVED: usize = 13;
pub const STYLE_RESERVED_VALUE: i64 = 0;
pub const PICTURE_LEGACY_VERSION: i64 = 3;
pub const PICTURE_LEGACY_EMPTY_FIELDS: usize = 8;
pub const PICTURE_RECORD_VERSION: i64 = 4;
pub const PICTURE_EMPTY_FIELDS: usize = 9;
pub const PICTURE_REF_FIELDS: usize = 9;
pub const PICTURE_INLINE_FIELDS: usize = 10;
pub const COLOR_LEGACY_VERSION: i64 = 3;
pub const COLOR_MODERN_VERSION: i64 = 4;
pub const AUTO_FONT_LEGACY_VERSION: i64 = 7;
pub const AUTO_FONT_MODERN_VERSION: i64 = 8;
pub const AUTO_FONT_FIELDS: &[i64] = &[3, 0, 1, 100];
pub const PLATFORM_COLOR: i64 = 3;
pub const AUTO_COLOR: i64 = 4;
pub const MEASURED_STYLE_COLORS: &[i64] = &[-10, -22, -3];
pub const EMPTY_PICTURE_KIND: i64 = 0;
pub const REF_PICTURE_KIND: i64 = 1;
pub const INLINE_PICTURE_KIND: i64 = 3;
pub const EMPTY_QUOTED_STRING: &str = "\"\"";
pub const PRINT_PARAMETER_IDS: &[i64] = &[0, 1, 3, 4, 6, 7, 8, 9, 13, 15, 16];
pub const PRINT_VALUE_TYPE: &str = "N";
pub const PRINT_VALUE_QUOTED_TYPE: &str = "\"N\"";

pub const HORIZONTAL_ALIGNS: &[(&str, i64)] = &[("Left", 0), ("Center", 1), ("Right", 2)];
pub const PICTURE_LOCATIONS: &[(&str, i64)] = &[("Left", 1), ("Top", 2), ("Center", 5)];
pub const TEXT_LOCATIONS: &[(&str, i64)] = &[("FirstSegment", 0), ("Middle", 1)];

pub fn horizontal_align_name(code: i64) -> Option<&'static str> {
    HORIZONTAL_ALIGNS
        .iter()
        .find_map(|&(name, value)| (value == code).then_some(name))
}

pub fn picture_location_name(code: i64) -> Option<&'static str> {
    PICTURE_LOCATIONS
        .iter()
        .find_map(|&(name, value)| (value == code).then_some(name))
}

pub fn text_location_name(code: i64) -> Option<&'static str> {
    TEXT_LOCATIONS
        .iter()
        .find_map(|&(name, value)| (value == code).then_some(name))
}

pub const ADDRESSING_ATTRIBUTE_STRING_MARKER: &str = "\"S\"";

pub fn is_addressing_attribute_string_marker(field: &str) -> bool {
    field == ADDRESSING_ATTRIBUTE_STRING_MARKER
}

pub fn format_addressing_attribute_string_value_xml(escaped_value: &str) -> String {
    if escaped_value.is_empty() {
        "\t\t\t\t\t\t<Value xsi:type=\"xs:string\"/>\r\n".to_string()
    } else {
        format!("\t\t\t\t\t\t<Value xsi:type=\"xs:string\">{escaped_value}</Value>\r\n")
    }
}
