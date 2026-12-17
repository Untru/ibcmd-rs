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
pub const MERGE: &str = "merge";
pub const NAMED_ITEM: &str = "namedItem";
pub const NAMED_ITEM_CELLS: &str = "NamedItemCells";
pub const TEXT_FILL: &str = "Text";
pub const ABSOLUTE_FONT: &str = "Absolute";

pub const SHEET_NAMESPACE: &str = "http://v8.1c.ru/8.2/data/spreadsheet";
pub const UI_NAMESPACE: &str = "http://v8.1c.ru/8.1/data/ui";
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
        "<mxl:settings xmlns:mxl=\"{SHEET_NAMESPACE}\" xmlns:v8=\"{CORE_NAMESPACE}\" xmlns:v8ui=\"{UI_NAMESPACE}\" xmlns:xsi=\"{XSI_NAMESPACE}\">{fragment}</mxl:settings>"
    )
}

pub fn text_cell(format: usize, localized: &str) -> String {
    format!("{{16,{format},{localized},0}}")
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
    let mut mask = 0;
    let mut values = Vec::new();
    if let Some(font) = font {
        mask |= 1;
        values.push(font.to_string());
    }
    if let Some(border) = border {
        mask |= 0b11110;
        values.extend(std::iter::repeat_n(border.to_string(), 4));
    }
    if let Some(width) = width {
        mask |= 128;
        values.push(width.to_string());
    }
    if fill {
        mask |= 32768;
        values.push("0".to_string());
    }
    if let Some(protection) = protection {
        mask |= 65536;
        values.push(u8::from(!protection).to_string());
    }
    if values.is_empty() {
        "{0}".to_string()
    } else {
        format!("{{{mask},{}}}", values.join(","))
    }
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
        format!(
            "{{0,1,\"Moxel\",{{\"#\",{VALUE_TYPE_UUID},{{8,1,12,{},{},{palette},0,\
             {{0,0}},{{0,0}},{{0,0}},{{0,0}},{{0,0}},{{0,0}},{},2,{}{},\
             {column_set},{},0,0,0,0,0,0,0,0,{},{{0}},{{0}},{{0}},\"\",\
             {{{{0,6,6,{{\"N\",1000}},7,{{\"N\",1000}},8,{{\"N\",1000}},9,{{\"N\",1000}},10,{{\"N\",1000}},\
             11,{{\"N\",1000}}}}}},{{0,-1,-1,-1,-1,00000000-0000-0000-0000-000000000000}},0,0,0,0,0,0,0,1,0,1,\
             {}{formats},{}{fonts},0,0,0,2,{{3,3,{{-1}}}},{{3,3,{{-3}}}},0,0,0,\"\",0,\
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
