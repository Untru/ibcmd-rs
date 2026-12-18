//! The embedded MOXCEL text-cell cohort, also written by the template writer.
//! Public native 8.3.27 and 8.5 records use the same row, text and format rules.

pub const ATTRIBUTES: &str = "Attributes";
pub const ATTRIBUTE: &str = "Attribute";
pub const SETTINGS: &str = "Settings";
pub const CELL: &str = "c";
pub const TYPE: &str = "type";
pub const DOCUMENT_TYPE: &str = "SpreadsheetDocument";
pub const VALUE_TYPE_UUID: &str = "e603103e-a318-4edc-a014-b1c6cf94d49f";
pub const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";
pub const COLUMN_ITEM: &str = "columnsItem";
pub const ROW_ITEM: &str = "rowsItem";
pub const ROW: &str = "row";
pub const LANGUAGE_SETTINGS: &str = "languageSettings";
pub const LANGUAGE_INFO: &str = "languageInfo";
pub const FONT: &str = "font";
pub const FORMAT: &str = "format";
pub const BORDER: &str = "border";
pub const BORDER_COLOR: &str = "borderColor";
pub const BACK_COLOR: &str = "backColor";
pub const WIDTH: &str = "width";
pub const HORIZONTAL_ALIGNMENT: &str = "horizontalAlignment";
pub const VERTICAL_ALIGNMENT: &str = "verticalAlignment";
pub const TEXT_PLACEMENT: &str = "textPlacement";
pub const FILL_TYPE: &str = "fillType";
pub const INDENT: &str = "indent";
pub const COLUMN_SIZE_CHANGE: &str = "columnSizeChange";
pub const DETAIL_REFERENCE: &str = "r";
pub const MERGE: &str = "merge";
pub const NAMED_ITEM: &str = "namedItem";
pub const NAMED_ITEM_CELLS: &str = "NamedItemCells";
pub const TEXT_FILL: &str = "Text";
pub const ABSOLUTE_FONT: &str = "Absolute";
pub const COLOR_AUTO: &str = "auto";
pub const DETAIL_REF_TYPE_UUID: &str = "3031edd8-c3df-47b2-98ca-47f628d4ec18";
pub const DEFAULT_FORM_BACK_COLOR_RECORD: &str = "{3,3,{-1}}";
pub const DEFAULT_FORM_TEXT_COLOR_RECORD: &str = "{3,3,{-3}}";

pub const ALLOWED_CELL_CHILDREN: &[&str] = &["f", "tl", DETAIL_REFERENCE];
pub const ALLOWED_FORMAT_CHILDREN: &[&str] = &[
    FONT,
    BORDER,
    BORDER_COLOR,
    WIDTH,
    HORIZONTAL_ALIGNMENT,
    VERTICAL_ALIGNMENT,
    BACK_COLOR,
    TEXT_PLACEMENT,
    FILL_TYPE,
    FORMAT,
    INDENT,
    COLUMN_SIZE_CHANGE,
];

pub const SHEET_NAMESPACE: &str = "http://v8.1c.ru/8.2/data/spreadsheet";
pub const UI_NAMESPACE: &str = "http://v8.1c.ru/8.1/data/ui";
pub const STYLE_COLOR_NAMESPACE: &str = "http://v8.1c.ru/8.1/data/ui/style";
pub const WEB_COLOR_NAMESPACE: &str = "http://v8.1c.ru/8.1/data/ui/colors/web";
pub const WIN_COLOR_NAMESPACE: &str = "http://v8.1c.ru/8.1/data/ui/colors/windows";
pub const PAL_COLOR_NAMESPACE: &str = "http://v8.1c.ru/8.3/data/ui/colors/palette";
pub const LINE: &str = "line";
pub const STYLE: &str = "style";
pub const UI_STYLE: &str = "v8ui:style";
pub const CELL_LINE_TYPE: &str = "SpreadsheetDocumentCellLineType";
pub const MAX_CELL_LINES: usize = 2048;
pub const CORE_NAMESPACE: &str = "http://v8.1c.ru/8.1/data/core";
pub const FORM_NAMESPACE: &str = "http://v8.1c.ru/8.3/xcf/logform";
pub const XSI_NAMESPACE: &str = "http://www.w3.org/2001/XMLSchema-instance";

/// Namespace scope of the existing embedded-spreadsheet decoder projection.
pub fn validation_document(fragment: &str) -> String {
    format!(
        "<mxl:settings xmlns:mxl=\"{SHEET_NAMESPACE}\" xmlns:v8=\"{CORE_NAMESPACE}\" xmlns:v8ui=\"{UI_NAMESPACE}\" xmlns:style=\"{STYLE_COLOR_NAMESPACE}\" xmlns:web=\"{WEB_COLOR_NAMESPACE}\" xmlns:win=\"{WIN_COLOR_NAMESPACE}\" xmlns:pal=\"{PAL_COLOR_NAMESPACE}\" xmlns:xsi=\"{XSI_NAMESPACE}\">{fragment}</mxl:settings>"
    )
}

pub fn is_color_element(name: &str) -> bool {
    matches!(name, BORDER_COLOR | BACK_COLOR)
}

pub fn canonical_color_prefix(namespace_uri: &str) -> Option<&'static str> {
    match namespace_uri {
        STYLE_COLOR_NAMESPACE => Some("style"),
        WEB_COLOR_NAMESPACE => Some("web"),
        WIN_COLOR_NAMESPACE => Some("win"),
        PAL_COLOR_NAMESPACE => Some("pal"),
        _ => None,
    }
}

pub fn horizontal_alignment_code(value: &str) -> Option<u32> {
    match value {
        "Left" => Some(0),
        "Right" => Some(2),
        "Justify" => Some(4),
        "Auto" => Some(5),
        "Center" => Some(6),
        _ => None,
    }
}

pub fn vertical_alignment_code(value: &str) -> Option<u32> {
    match value {
        "Top" => Some(0),
        "Bottom" => Some(8),
        "Center" => Some(24),
        _ => None,
    }
}

pub fn text_placement_code(value: &str) -> Option<u32> {
    match value {
        "Auto" => Some(0),
        "Cut" => Some(1),
        "Block" => Some(2),
        "Wrap" => Some(3),
        _ => None,
    }
}

pub fn column_size_change_code(value: &str) -> Option<u32> {
    match value {
        "Normal" => Some(0),
        "QuickChange" => Some(1),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorValue<'a> {
    Auto,
    Rgb(u8, u8, u8),
    Style(&'a str),
    Web(&'a str),
    Windows(&'a str),
    Palette(&'a str),
}

pub fn parse_color_value(text: &str) -> Option<ColorValue<'_>> {
    if text == COLOR_AUTO {
        return Some(ColorValue::Auto);
    }
    if let Some(hex) = text.strip_prefix('#') {
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        return Some(ColorValue::Rgb(r, g, b));
    }
    let (prefix, name) = text.split_once(':')?;
    if name.is_empty() {
        return None;
    }
    match prefix {
        "style" => Some(ColorValue::Style(name)),
        "web" => Some(ColorValue::Web(name)),
        "win" | "windows" => Some(ColorValue::Windows(name)),
        "pal" => Some(ColorValue::Palette(name)),
        _ => None,
    }
}

pub fn color_auto_record() -> &'static str {
    "{3,4,{0}}"
}

pub fn color_rgb_record(r: u8, g: u8, b: u8) -> String {
    let bgr = u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16);
    format!("{{3,0,{{{bgr}}}}}")
}

pub fn color_windows_record(code: i32) -> String {
    format!("{{3,1,{{{code}}}}}")
}

pub fn color_web_record(code: i32) -> String {
    format!("{{3,2,{{{code}}}}}")
}

pub fn color_style_record(code: i32) -> String {
    format!("{{3,3,{{{code}}}}}")
}

pub fn color_palette_record(index: u8) -> String {
    format!("{{4,4,{{{index}}},5}}")
}

pub fn text_cell(format: usize, localized: &str) -> String {
    text_cell_with_detail_ref(format, localized, None)
}

pub fn text_cell_with_detail_ref(
    format: usize,
    localized: &str,
    detail_ref: Option<u32>,
) -> String {
    match detail_ref {
        None => format!("{{16,{format},{localized},0}}"),
        Some(index) => {
            format!("{{20,{format},{{\"#\",{DETAIL_REF_TYPE_UUID},{{{index}}}}},{localized},0}}")
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FormatSpec {
    pub font: Option<usize>,
    pub border: Option<usize>,
    pub border_color: Option<usize>,
    pub width: Option<u32>,
    pub horizontal_alignment: Option<u32>,
    pub vertical_alignment: Option<u32>,
    pub back_color: Option<usize>,
    pub text_placement: Option<u32>,
    pub fill: bool,
    pub protection: Option<bool>,
    pub number_format: Option<usize>,
    pub indent: Option<u32>,
    pub column_size_change: Option<u32>,
}

pub fn encode_format(spec: &FormatSpec) -> String {
    let mut mask: u64 = 0;
    let mut values = Vec::new();
    if let Some(font) = spec.font {
        mask |= 1 << 0;
        values.push(font.to_string());
    }
    if let Some(border) = spec.border {
        mask |= 0b11110;
        values.extend(std::iter::repeat_n(border.to_string(), 4));
    }
    if let Some(border_color) = spec.border_color {
        mask |= 1 << 5;
        values.push(border_color.to_string());
    }
    if let Some(width) = spec.width {
        mask |= 1 << 7;
        values.push(width.to_string());
    }
    if let Some(horizontal_alignment) = spec.horizontal_alignment {
        mask |= 1 << 8;
        values.push(horizontal_alignment.to_string());
    }
    if let Some(vertical_alignment) = spec.vertical_alignment {
        mask |= 1 << 9;
        values.push(vertical_alignment.to_string());
    }
    if let Some(back_color) = spec.back_color {
        mask |= 1 << 11;
        values.push(back_color.to_string());
    }
    if let Some(text_placement) = spec.text_placement {
        mask |= 1 << 14;
        values.push(text_placement.to_string());
    }
    if spec.fill {
        mask |= 1 << 15;
        values.push("0".to_string());
    }
    if let Some(protection) = spec.protection {
        mask |= 1 << 16;
        values.push(u8::from(!protection).to_string());
    }
    if let Some(number_format) = spec.number_format {
        mask |= 1 << 24;
        values.push(number_format.to_string());
    }
    if let Some(indent) = spec.indent {
        mask |= 1 << 30;
        values.push(indent.to_string());
    }
    if let Some(column_size_change) = spec.column_size_change {
        mask |= 1u64 << 33;
        values.push(column_size_change.to_string());
    }
    if values.is_empty() {
        "{0}".to_string()
    } else {
        format!("{{{mask},{}}}", values.join(","))
    }
}

pub fn text_format(
    font: Option<usize>,
    width: Option<u32>,
    fill: bool,
    protection: Option<bool>,
) -> String {
    text_format_with_border(font, width, fill, protection, None)
}

/// The regular cell border occupies all four edge slots of the format.
pub fn text_format_with_border(
    font: Option<usize>,
    width: Option<u32>,
    fill: bool,
    protection: Option<bool>,
    border: Option<usize>,
) -> String {
    encode_format(&FormatSpec {
        font,
        border,
        width,
        fill,
        protection,
        ..FormatSpec::default()
    })
}

pub fn absolute_font(
    face: &str,
    height_tenths: i32,
    bold: bool,
    italic: bool,
    underline: bool,
    strikeout: bool,
    scale: u32,
) -> String {
    let weight = if bold { 700 } else { 400 };
    format!(
        "{{7,0,575,{height_tenths},0,0,0,{weight},{},{},{},0,0,0,0,0,{face},1,{scale}}}",
        u8::from(italic),
        u8::from(underline),
        u8::from(strikeout)
    )
}

/// Complete stored row, before the document's column table.
pub fn row(index: u32, format: usize, cells: &[(u32, String)]) -> String {
    let count = cells.len();
    let cells = cells
        .iter()
        .map(|(column, cell)| format!(",{column},{cell}"))
        .collect::<String>();
    format!(",{index},{format},{count}{cells}")
}

/// Inverse of the cell descriptors in ibcmd_moxel::parse_moxel_line_table.
pub fn cell_line(style: &str, width: u32, gap: bool) -> Option<String> {
    if width > 1024 {
        return None;
    }
    let code = match style {
        "None" => 0,
        "Solid" => 1,
        "Dotted" => 2,
        "Double" => 3,
        "ThinDashed" => 4,
        "ThickDashed" => 5,
        "LargeDashed" => 6,
        _ => return None,
    };
    Some(format!(
        "1,{{4,0,{{0}},{code},{width},0,f527dc88-1d39-40b3-bcbb-d98b690ead68,{}}},0",
        u8::from(gap)
    ))
}

pub struct Document<'a> {
    pub language: &'a str,
    pub default_format: &'a str,
    pub template: bool,
    pub rows: &'a [String],
    pub columns: u32,
    pub height: u32,
    pub merges: &'a str,
    pub formats: &'a [String],
    pub fonts: &'a [String],
}

impl Document<'_> {
    pub fn encode(&self) -> String {
        self.encode_with_lines(&[])
    }

    pub fn encode_with_lines(&self, lines: &[String]) -> String {
        self.encode_with_columns(lines, 0, &[])
    }

    /// The unnamed column set stores a default followed by sparse index/format pairs.
    pub fn encode_with_columns(
        &self,
        lines: &[String],
        default: u32,
        columns: &[(u32, u32)],
    ) -> String {
        self.encode_with_tables(lines, default, columns, &[], &[])
    }

    /// Full MOXCEL record with optional number-format and color-palette tables.
    pub fn encode_with_tables(
        &self,
        lines: &[String],
        default: u32,
        columns: &[(u32, u32)],
        number_formats: &[String],
        extra_colors: &[String],
    ) -> String {
        use std::fmt::Write;
        let mut column_set = format!("{{{},{default},{NIL_UUID},{}", self.columns, columns.len());
        for (index, format) in columns {
            write!(column_set, ",{index},{format}").unwrap();
        }
        column_set.push('}');
        let palette = if lines.is_empty() {
            "{0}".to_owned()
        } else {
            format!("{{{},{}}}", lines.len(), lines.join(","))
        };
        let formats = self
            .formats
            .iter()
            .map(|value| format!(",{value}"))
            .collect::<String>();
        let fonts = self
            .fonts
            .iter()
            .map(|value| format!(",{value}"))
            .collect::<String>();
        let number_format_table = if number_formats.is_empty() {
            "0".to_owned()
        } else {
            format!("{},{}", number_formats.len(), number_formats.join(","))
        };
        let color_count = 2 + extra_colors.len();
        let extra_color_entries = extra_colors
            .iter()
            .map(|value| format!(",{value}"))
            .collect::<String>();
        format!(
            "{{0,1,\"Moxel\",{{\"#\",{VALUE_TYPE_UUID},{{8,1,12,{},{},{palette},0,\
             {{0,0}},{{0,0}},{{0,0}},{{0,0}},{{0,0}},{{0,0}},{},2,{}{},\
             {column_set},{},0,0,0,0,0,0,0,0,{},{{0}},{{0}},{{0}},\"\",\
             {{{{0,6,6,{{\"N\",1000}},7,{{\"N\",1000}},8,{{\"N\",1000}},9,{{\"N\",1000}},10,{{\"N\",1000}},\
             11,{{\"N\",1000}}}}}},{{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000}},0,0,0,0,0,0,0,1,0,1,\
             {}{formats},{}{fonts},{number_format_table},0,0,{color_count},{DEFAULT_FORM_BACK_COLOR_RECORD},{DEFAULT_FORM_TEXT_COLOR_RECORD}{extra_color_entries},0,0,0,\"\",0,\
             {{3,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,\"\",0,0,0,0,0,0,0}},{{0}},0,0,0,1,0,0,0}}}}}}",
            self.language,
            self.default_format,
            u8::from(self.template),
            self.rows.len(),
            self.rows.join(""),
            self.height,
            self.merges,
            self.formats.len(),
            self.fonts.len(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_text_row_font_and_format_records_are_complete() {
        let cell = text_cell(1, "{1,1,{\"ru\",\"Coverage\"}}");
        assert_eq!(cell, "{16,1,{1,1,{\"ru\",\"Coverage\"}},0}");
        assert_eq!(
            row(0, 0, &[(0, cell)]),
            ",0,0,1,0,{16,1,{1,1,{\"ru\",\"Coverage\"}},0}"
        );
        assert_eq!(text_format(Some(0), None, true, None), "{32769,0,0}");
        assert_eq!(text_format(None, Some(20), false, None), "{128,20}");
        assert_eq!(
            text_format(None, Some(72), false, Some(false)),
            "{65664,72,1}"
        );
        assert_eq!(
            absolute_font("\"Arial\"", 100, false, false, false, false, 100),
            "{7,0,575,100,0,0,0,400,0,0,0,0,0,0,0,0,\"Arial\",1,100}"
        );
    }
    #[test]
    fn text_document_matches_the_complete_native_saved_record() {
        let formats = vec![text_format(Some(0), None, true, None)];
        let fonts = vec![absolute_font(
            "\"Arial\"",
            100,
            false,
            false,
            false,
            false,
            100,
        )];
        let rows = vec![row(
            0,
            0,
            &[(0, text_cell(1, "{1,1,{\"ru\",\"Coverage\"}}"))],
        )];
        let document = Document {
            language: "{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0}",
            default_format: &formats[0],
            template: true,
            rows: &rows,
            columns: 2,
            height: 1,
            merges: "{1,{0,0,1,0,0}}",
            formats: &formats,
            fonts: &fonts,
        };
        assert_eq!(
            document.encode(),
            "{0,1,\"Moxel\",{\"#\",e603103e-a318-4edc-a014-b1c6cf94d49f,{8,1,12,{\"ru\",\"ru\",0,1,\"ru\",\"Русский\",\"Русский\",0},{32769,0,0},{0},0,{0,0},{0,0},{0,0},{0,0},{0,0},{0,0},1,2,1,0,0,1,0,{16,1,{1,1,{\"ru\",\"Coverage\"}},0},{2,0,00000000-0000-0000-0000-000000000000,0},1,0,0,0,0,0,0,0,0,{1,{0,0,1,0,0}},{0},{0},{0},\"\",{{0,6,6,{\"N\",1000},7,{\"N\",1000},8,{\"N\",1000},9,{\"N\",1000},10,{\"N\",1000},11,{\"N\",1000}}},{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000},0,0,0,0,0,0,0,1,0,1,1,{32769,0,0},1,{7,0,575,100,0,0,0,400,0,0,0,0,0,0,0,0,\"Arial\",1,100},0,0,0,2,{3,3,{-1}},{3,3,{-3}},0,0,0,\"\",0,{3,0,0,100,1,1,0,1,1,0,0,0,0,0,0,0,0,0,0,0,0,\"\",0,0,0,0,0,0,0},{0},0,0,0,1,0,0,0}}}",
            "complete native-saved MOXCEL record"
        );
    }
}
