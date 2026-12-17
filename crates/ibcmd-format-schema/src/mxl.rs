//! Single declarative schema tables for 1C MOXCEL (`Template.xml`) spreadsheet
//! records: `<format>` bitmask members and enum codes, `<printSettings>` keys
//! and enum codes, `<drawing>` picture-size codes, fill patterns, report style
//! colors, and protocol UUID/namespace constants.

/// Spreadsheet page break lists in their serialized order.
pub const VERTICAL_PAGE_BREAK: &str = "verticalPageBreak";
pub const HORIZONTAL_PAGE_BREAK: &str = "horizontalPageBreak";
/// Extension spreadsheet template base document and merge-mode tags.
pub const BASE_SHEET_TAG: &str = "baseSheet";
pub const EXTENSION_METHOD_TAG: &str = "extensionMethod";

/// Stored MOXCEL trailer code for `<extensionMethod>` (`Merge` = `1`, `Replace` = `0`).
pub fn mxl_extension_method_code(value: Option<&str>) -> Option<&'static str> {
    match value {
        None | Some("Merge") => Some("1"),
        Some("Replace") => Some("0"),
        Some(_) => None,
    }
}

pub const CELL_LINE_KIND: &str = "f527dc88-1d39-40b3-bcbb-d98b690ead68";
pub const DRAWING_LINE_KIND: &str = "b7438842-27cc-42a3-846f-2250cd9c1bc3";
pub const REFERENCE_VALUE_TYPE: &str = "3031edd8-c3df-47b2-98ca-47f628d4ec18";
pub const STRUCTURE_VALUE_TYPE: &str = "4238019d-7e49-4fc9-91db-b6b951d5cf8e";
pub const ARRAY_VALUE_TYPE: &str = "51e7a0d2-530b-11d4-b98a-008048da3034";

pub const CHART_DRAWING_TYPE: &str = "a8b97779-1a4b-4059-b09c-807f86d2a461";
pub const GANTT_CHART_DRAWING_TYPE: &str = "e5fdc112-5c84-4a16-9728-72b85692b6e2";
pub const CHART_DRAWING_VALUE_PREFIX: &str =
    "{0,1,\"Chart\",{\"#\",3543ef08-3316-4f7e-9447-0cd0a1cbf1d5,";
pub const GANTT_CHART_DRAWING_VALUE_PREFIX: &str =
    "{0,1,\"GanttChart\",{\"#\",3a6e63bf-16aa-42eb-b48c-2fff9670ad2f,";

pub const PALETTE_COLORS_NS: &str = "http://v8.1c.ru/8.1/data/ui/colors/palette";
pub const WEB_COLORS_NS: &str = "http://v8.1c.ru/8.1/data/ui/colors/web";
pub const WINDOWS_COLORS_NS: &str = "http://v8.1c.ru/8.1/data/ui/colors/windows";
pub const CURRENT_CONFIG_NS: &str = "http://v8.1c.ru/8.1/data/enterprise/current-config";
pub const SYSTEM_FONTS_NS: &str = "http://v8.1c.ru/8.1/data/ui/fonts/system";

pub const DRAWING_BORDER_FLAG_TAGS: [&str; 4] = [
    "drawingHaveLeftBorder",
    "drawingHaveTopBorder",
    "drawingHaveRightBorder",
    "drawingHaveBottomBorder",
];

pub const DEFAULT_GROUP_COLOR_SPELLINGS: [&str; 4] = [
    "style:FormBackColor",
    "style:FormTextColor",
    "style:FormBackColor",
    "style:FormTextColor",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MxlFormatEnum {
    HorizontalAlignment,
    VerticalAlignment,
    TextPlacement,
    FillType,
    DetailsUse,
    ColumnSizeChange,
    PicHorizontalAlignment,
    PicVerticalAlignment,
    PictureSizeMode,
    TextPosition,
}

/// Declarative classification of one `<format>` child element in `Template.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MxlFormatMember {
    Font,
    AllBorders,
    LineRef(u32),
    DrawingBorderFlagIgnored,
    InvertedBool(u32),
    BoolFlag(u32),
    MarkIncompleteFalseOnly,
    ColorSlot(u32),
    I64(u32),
    Usize(u32),
    Pattern,
    Enum(u32, MxlFormatEnum),
    ValueType,
    NumberFormat(u32),
    ControlType,
    Mask,
    PicIndex,
}

pub fn mxl_format_member(tag: &str, drawing: bool) -> Option<MxlFormatMember> {
    use MxlFormatEnum as E;
    use MxlFormatMember as M;
    Some(match tag {
        "font" => M::Font,
        "border" if !drawing => M::AllBorders,
        "leftBorder" if !drawing => M::LineRef(1),
        "topBorder" => M::LineRef(2),
        "rightBorder" if !drawing => M::LineRef(3),
        "bottomBorder" if !drawing => M::LineRef(4),
        "drawingBorder" if drawing => M::LineRef(1),
        "drawingHaveLeftBorder"
        | "drawingHaveTopBorder"
        | "drawingHaveRightBorder"
        | "drawingHaveBottomBorder"
            if drawing =>
        {
            M::DrawingBorderFlagIgnored
        }
        "print" if drawing => M::InvertedBool(4),
        "borderColor" => M::ColorSlot(5),
        "height" => M::I64(6),
        "width" => M::Usize(7),
        "horizontalAlignment" => M::Enum(8, E::HorizontalAlignment),
        "verticalAlignment" => M::Enum(9, E::VerticalAlignment),
        "textColor" => M::ColorSlot(10),
        "backColor" => M::ColorSlot(11),
        "pattern" => M::Pattern,
        "patternColor" => M::ColorSlot(13),
        "textPlacement" => M::Enum(14, E::TextPlacement),
        "fillType" => M::Enum(15, E::FillType),
        "protection" => M::InvertedBool(16),
        "hidden" => M::BoolFlag(17),
        "textOrientation" => M::Usize(18),
        "detailsUse" => M::Enum(19, E::DetailsUse),
        "bySelectedColumns" => M::BoolFlag(20),
        "markNegatives" => M::BoolFlag(21),
        "containsValue" => M::BoolFlag(22),
        "valueType" => M::ValueType,
        "format" => M::NumberFormat(24),
        "controlType" => M::ControlType,
        "hyperLink" => M::BoolFlag(26),
        "autoMarkIncomplete" => M::BoolFlag(28),
        "markIncomplete" => M::MarkIncompleteFalseOnly,
        "indent" => M::Usize(30),
        "autoIndent" => M::Usize(31),
        "editFormat" => M::NumberFormat(32),
        "columnSizeChange" => M::Enum(33, E::ColumnSizeChange),
        "mask" => M::Mask,
        "picIndex" => M::PicIndex,
        "picHorizontalAlignment" => M::Enum(36, E::PicHorizontalAlignment),
        "picVerticalAlignment" => M::Enum(37, E::PicVerticalAlignment),
        "pictureSizeMode" => M::Enum(38, E::PictureSizeMode),
        "textPosition" => M::Enum(39, E::TextPosition),
        "autoWidthCalculation" => M::BoolFlag(40),
        "widthWeightFactor" => M::Usize(41),
        "leftMargin" => M::Usize(42),
        "topMargin" => M::Usize(43),
        "rightMargin" => M::Usize(44),
        "bottomMargin" => M::Usize(45),
        _ => return None,
    })
}

pub fn mxl_format_enum_code(kind: MxlFormatEnum, value: &str) -> Option<&'static str> {
    use MxlFormatEnum as E;
    Some(match (kind, value) {
        (E::HorizontalAlignment, "Left") => "0",
        (E::HorizontalAlignment, "Right") => "2",
        (E::HorizontalAlignment, "Justify") => "4",
        (E::HorizontalAlignment, "Auto") => "5",
        (E::HorizontalAlignment, "Center") => "6",
        (E::VerticalAlignment | E::PicVerticalAlignment, "Top") => "0",
        (E::VerticalAlignment | E::PicVerticalAlignment, "Center") => "24",
        (E::VerticalAlignment | E::PicVerticalAlignment, "Bottom") => "8",
        (E::TextPlacement, "Auto") => "0",
        (E::TextPlacement, "Cut") => "1",
        (E::TextPlacement, "Block") => "2",
        (E::TextPlacement, "Wrap") => "3",
        (E::FillType, "Text") => "0",
        (E::FillType, "Parameter") => "1",
        (E::FillType, "Template") => "2",
        (E::DetailsUse, "Cell") => "0",
        (E::DetailsUse, "Row") => "1",
        (E::DetailsUse, "WithoutProcessing") => "2",
        (E::ColumnSizeChange, "Normal") => "0",
        (E::ColumnSizeChange, "QuickChange") => "1",
        (E::PicHorizontalAlignment, "Left") => "0",
        (E::PicHorizontalAlignment, "Right") => "2",
        (E::PicHorizontalAlignment, "Auto") => "5",
        (E::PicHorizontalAlignment, "Center") => "6",
        (E::PictureSizeMode, "RealSize") => "0",
        (E::PictureSizeMode, "Stretch") => "1",
        (E::PictureSizeMode, "Proportionally") => "2",
        (E::PictureSizeMode, "AutoSize") => "4",
        (E::PictureSizeMode, "ByFontSize") => "7",
        (E::TextPosition, "Left") => "0",
        (E::TextPosition, "Right") => "1",
        (E::TextPosition, "Top") => "2",
        (E::TextPosition, "Bottom") => "3",
        (E::TextPosition, "OnTop") => "4",
        (E::TextPosition, "Auto") => "5",
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MxlPrintEnum {
    PageOrientation,
    DuplexType,
    PagePlacementAlternation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MxlPrintSettingKind {
    Number,
    QuotedString,
    Flag,
    Decimal,
    Enum(MxlPrintEnum),
}

pub fn mxl_print_setting(tag: &str) -> Option<(usize, MxlPrintSettingKind)> {
    use MxlPrintEnum as E;
    use MxlPrintSettingKind as K;
    Some(match tag {
        "paper" => (0, K::Number),
        "pageSize" => (0, K::QuotedString),
        "pageOrientation" => (1, K::Enum(E::PageOrientation)),
        "scale" => (2, K::Number),
        "collate" => (3, K::Flag),
        "copies" => (4, K::Number),
        "perPage" => (5, K::Number),
        "topMargin" => (6, K::Number),
        "leftMargin" => (7, K::Number),
        "bottomMargin" => (8, K::Number),
        "rightMargin" => (9, K::Number),
        "headerSize" => (10, K::Number),
        "footerSize" => (11, K::Number),
        "fitToPage" => (12, K::Flag),
        "blackAndWhite" => (13, K::Flag),
        "printerName" => (14, K::QuotedString),
        "paperSource" => (15, K::Number),
        "pageWidth" => (16, K::Decimal),
        "pageHeight" => (17, K::Decimal),
        "duplexType" => (19, K::Enum(E::DuplexType)),
        "pagePlacementAlternation" => (20, K::Enum(E::PagePlacementAlternation)),
        "firstPageNumber" => (21, K::Number),
        _ => return None,
    })
}

pub fn mxl_print_enum_record(kind: MxlPrintEnum, value: &str) -> Option<&'static str> {
    use MxlPrintEnum as E;
    Some(match (kind, value) {
        (E::PageOrientation, "Portrait") => "{\"N\",1}",
        (E::PageOrientation, "Landscape") => "{\"N\",2}",
        (E::DuplexType, "None") => "{\"N\",1}",
        (E::DuplexType, "FlipPagesLeft") => "{\"N\",2}",
        (E::DuplexType, "UsePrinterSettings") => "{\"N\",4}",
        (E::PagePlacementAlternation, "Auto") => "{\"N\",0}",
        _ => return None,
    })
}

pub fn mxl_drawing_picture_size_code(value: &str) -> Option<u8> {
    Some(match value {
        "RealSize" => 0,
        "Stretch" => 1,
        "Proportionally" => 2,
        "Tile" => 3,
        "AutoSize" => 4,
        "ByFontSize" => 7,
        _ => return None,
    })
}

pub fn mxl_pattern_code(text: &str) -> Option<usize> {
    match text {
        "Solid" => Some(0),
        "WithoutPattern" => Some(255),
        other => other
            .strip_prefix("Pattern")
            .and_then(|number| number.parse::<usize>().ok())
            .filter(|number| (1..=18).contains(number)),
    }
}

pub fn mxl_report_style_color(name: &str) -> Option<(i32, u32)> {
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

    #[test]
    fn mxl_tables_resolve_known_codes() {
        assert_eq!(
            mxl_format_member("horizontalAlignment", false),
            Some(MxlFormatMember::Enum(8, MxlFormatEnum::HorizontalAlignment))
        );
        assert_eq!(
            mxl_format_enum_code(MxlFormatEnum::HorizontalAlignment, "Center"),
            Some("6")
        );
        assert_eq!(
            mxl_print_setting("duplexType"),
            Some((19, MxlPrintSettingKind::Enum(MxlPrintEnum::DuplexType)))
        );
        assert_eq!(
            mxl_print_enum_record(MxlPrintEnum::DuplexType, "UsePrinterSettings"),
            Some("{\"N\",4}")
        );
        assert_eq!(mxl_drawing_picture_size_code("Tile"), Some(3));
        assert_eq!(mxl_pattern_code("Pattern18"), Some(18));
        assert_eq!(mxl_pattern_code("Pattern19"), None);
        assert_eq!(
            mxl_report_style_color("ReportLineColor"),
            Some((-28, 8_765_644))
        );
    }
}
