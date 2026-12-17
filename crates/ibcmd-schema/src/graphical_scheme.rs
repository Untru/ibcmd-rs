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
pub const PRINT_ORIENTATION: i64 = 1;
pub const PRINT_MONOCHROME: i64 = 13;
pub const PRINT_FIT: i64 = 16;
pub const PORTRAIT: i64 = 1;

pub const ITEM_BASE_VERSION: i64 = 4;
pub const DECORATION: i64 = 0;
pub const DECORATION_VERSION: i64 = 2;
pub const DECORATION_GEOMETRY_VERSION: i64 = 6;
pub const STYLE_VERSION: i64 = 7;
pub const STYLE_FIELDS: usize = 14;
pub const STYLE_GROUP_NUMBER: usize = 12;
pub const STYLE_RESERVED: usize = 13;
pub const STYLE_RESERVED_VALUE: i64 = 0;
pub const PICTURE_RECORD_VERSION: i64 = 4;
pub const COLOR_LEGACY_VERSION: i64 = 3;
pub const COLOR_MODERN_VERSION: i64 = 4;
pub const AUTO_FONT_LEGACY_VERSION: i64 = 7;
pub const AUTO_FONT_MODERN_VERSION: i64 = 8;
pub const AUTO_FONT_FIELDS: &[i64] = &[3, 0, 1, 100];
pub const PLATFORM_COLOR: i64 = 3;
pub const AUTO_COLOR: i64 = 4;
pub const MEASURED_STYLE_COLORS: &[i64] = &[-10, -22, -3];
pub const EMPTY_PICTURE_KIND: i64 = 0;
pub const INLINE_PICTURE_KIND: i64 = 3;
pub const PRINT_PARAMETER_IDS: &[i64] = &[0, 1, 3, 4, 6, 7, 8, 9, 13, 15, 16];
pub const PRINT_VALUE_TYPE: &str = "N";
