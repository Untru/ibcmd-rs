//! Border and line spellings.
//!
//! Two different enumerations share three names -- `WithoutBorder`, `Single`
//! and `Double` -- and they are **not** two views of one table:
//!
//! - [`CONTROL_BORDER_STYLES`] is the platform's `ControlBorderType`: what a
//!   style item's border value stores, and what the planner's `<pl:border>`
//!   spells. The planner's own table carried only the three members it
//!   measured (`WithoutBorder`, `Single`, `Double`), a strict subset of this
//!   one;
//! - [`CHART_LINE_TYPES`] is `v8ui:ChartLineType`, what a planner chart's line
//!   spells (`Solid`, `Dotted`, `Dashed`, `DashDotted`). `Dotted` is `2` here
//!   and `2` is `Embossed` in the border table, so merging them would silently
//!   turn one into the other. Keeping both here, under names that say which is
//!   which, is the point.

/// The `ControlBorderType` a style item's border value stores.
pub const CONTROL_BORDER_STYLES: &[(&str, i64)] = &[
    ("WithoutBorder", 0),
    ("Single", 1),
    ("Embossed", 2),
    ("Indented", 3),
    ("Underline", 4),
    ("DoubleUnderline", 5),
    ("Rounded", 6),
    ("Overline", 7),
    ("Double", 200),
];

/// The `v8ui:ChartLineType` a planner chart line stores.
pub const CHART_LINE_TYPES: &[(&str, i64)] = &[
    ("None", 0),
    ("Solid", 1),
    ("Dotted", 2),
    ("Dashed", 3),
    ("DashDotted", 4),
];

/// The `ControlBorderType` name a stored code means.
pub fn control_border_name(code: i64) -> Option<&'static str> {
    CONTROL_BORDER_STYLES
        .iter()
        .find_map(|(name, candidate)| (*candidate == code).then_some(*name))
}

/// The code a `ControlBorderType` name is stored by.
pub fn control_border_code(name: &str) -> Option<i64> {
    CONTROL_BORDER_STYLES
        .iter()
        .find_map(|(candidate, code)| (candidate == &name).then_some(*code))
}

/// The code a `v8ui:ChartLineType` name is stored by.
pub fn chart_line_type_code(name: &str) -> Option<i64> {
    CHART_LINE_TYPES
        .iter()
        .find_map(|(candidate, code)| (candidate == &name).then_some(*code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_border_styles_are_bidirectional() {
        for (name, code) in CONTROL_BORDER_STYLES {
            assert_eq!(control_border_name(*code), Some(*name));
            assert_eq!(control_border_code(name), Some(*code));
        }
        assert_eq!(control_border_code("DoubleUnderline"), Some(5));
        assert_eq!(control_border_code("Rounded"), Some(6));
        assert_eq!(control_border_name(8), None);
    }

    /// `ibcmd-schema` owns the stored-code spelling the storage readers use;
    /// this table is the same enumeration. `ibcmd-1c-vocab` depends on the
    /// schema, so the check runs here rather than duplicating the mapping
    /// there.
    #[test]
    fn the_schema_spells_the_same_control_border_styles() {
        for (name, code) in CONTROL_BORDER_STYLES {
            assert_eq!(
                ibcmd_schema::metadata_storage_facts::border_style_xml(&code.to_string()),
                Some(*name)
            );
        }
    }

    #[test]
    fn chart_lines_keep_their_own_codes() {
        assert_eq!(chart_line_type_code("None"), Some(0));
        assert_eq!(chart_line_type_code("Solid"), Some(1));
        assert_eq!(chart_line_type_code("Dotted"), Some(2));
        assert_eq!(chart_line_type_code("DashDotted"), Some(4));
        assert_eq!(chart_line_type_code("Embossed"), None);
        assert_eq!(control_border_code("Dotted"), None);
    }
}
