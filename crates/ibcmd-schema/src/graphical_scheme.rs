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
