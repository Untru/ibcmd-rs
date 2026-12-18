//! Strict embedded text-cell settings. Other embedded cohorts retain their
//! existing writer; unclassified cell or formatting content is refused.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow, bail, ensure};
use ibcmd_1c_text::format_1c_string;
use ibcmd_form_schema::embedded_spreadsheet as stored;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};

use stored::{
    CORE_NAMESPACE as CORE_NS, FORM_NAMESPACE as FORM_NS, SHEET_NAMESPACE as SHEET_NS,
    XSI_NAMESPACE as XSI_NS,
};

type Namespaces = BTreeMap<String, String>;

fn namespaces(element: &XmlElement, inherited: &Namespaces) -> Namespaces {
    let mut scope = inherited.clone();
    for attribute in element.attributes() {
        if let AttributeKind::Namespace(prefix) = attribute.kind() {
            scope.insert(
                prefix.clone().unwrap_or_default(),
                attribute.value().to_string(),
            );
        }
    }
    scope
}

fn namespace<'a>(element: &XmlElement, scope: &'a Namespaces) -> Option<&'a str> {
    scope
        .get(element.name().prefix().unwrap_or_default())
        .map(String::as_str)
}

fn elements(element: &XmlElement) -> Result<Vec<&XmlElement>> {
    element
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Element(value) => Some(Ok(value)),
            XmlNode::Text(text) if text.value().trim().is_empty() => None,
            _ => Some(Err(anyhow!(
                "embedded spreadsheet contains non-element content"
            ))),
        })
        .collect()
}

fn selection_elements(element: &XmlElement) -> impl Iterator<Item = &XmlElement> {
    element.children().iter().filter_map(|node| match node {
        XmlNode::Element(element) => Some(element),
        _ => None,
    })
}

fn attribute<'a>(element: &'a XmlElement, name: &str) -> Option<&'a str> {
    element
        .attributes()
        .iter()
        .find_map(|attribute| match attribute.kind() {
            AttributeKind::Ordinary(key) if key.raw() == name => Some(attribute.value()),
            _ => None,
        })
}

#[derive(Debug, PartialEq, Eq)]
struct Node {
    name: String,
    attributes: BTreeMap<String, String>,
    children: Vec<Node>,
    text: String,
}

impl Node {
    fn read(element: &XmlElement, inherited: &Namespaces) -> Result<Self> {
        Self::read_bounded(element, inherited, 0)
    }

    fn read_bounded(element: &XmlElement, inherited: &Namespaces, depth: usize) -> Result<Self> {
        ensure!(
            depth < 64,
            "embedded spreadsheet nesting exceeds codec limit"
        );
        let scope = namespaces(element, inherited);
        let name = match namespace(element, &scope) {
            Some(SHEET_NS) => element.name().local().to_string(),
            Some(CORE_NS) => format!("v8:{}", element.name().local()),
            Some(stored::UI_NAMESPACE) if element.name().local() == stored::STYLE => {
                stored::UI_STYLE.to_owned()
            }
            _ => bail!("embedded spreadsheet has an unknown element namespace"),
        };
        let mut node = Self {
            name,
            attributes: BTreeMap::new(),
            children: Vec::new(),
            text: String::new(),
        };
        for attribute in element.attributes() {
            if let AttributeKind::Ordinary(key) = attribute.kind() {
                let (name, value) = match key.prefix() {
                    None => (key.raw().to_string(), attribute.value().to_string()),
                    Some(prefix) => {
                        let (ns, type_name, canonical) = match node.name.as_str() {
                            stored::NAMED_ITEM => (SHEET_NS, stored::NAMED_ITEM_CELLS, "mxl"),
                            stored::UI_STYLE => {
                                (stored::UI_NAMESPACE, stored::CELL_LINE_TYPE, "v8ui")
                            }
                            _ => {
                                bail!("embedded spreadsheet has an unsupported qualified attribute")
                            }
                        };
                        ensure!(
                            key.local() == stored::TYPE
                                && scope.get(prefix).map(String::as_str) == Some(XSI_NS)
                                && attribute
                                    .value()
                                    .split_once(':')
                                    .is_some_and(|(prefix, name)| name == type_name
                                        && scope.get(prefix).map(String::as_str) == Some(ns)),
                            "embedded spreadsheet has an unsupported qualified attribute"
                        );
                        (
                            format!("xsi:{}", stored::TYPE),
                            format!("{canonical}:{type_name}"),
                        )
                    }
                };
                ensure!(
                    node.attributes.insert(name, value).is_none(),
                    "embedded spreadsheet repeats an attribute"
                );
            }
        }
        for child in element.children() {
            match child {
                XmlNode::Element(child) => {
                    node.children
                        .push(Self::read_bounded(child, &scope, depth + 1)?)
                }
                XmlNode::Text(text) => node.text.push_str(text.value()),
                _ => bail!("embedded spreadsheet contains unsupported XML content"),
            }
        }
        if !node.children.is_empty() && node.text.trim().is_empty() {
            node.text.clear();
        }
        if stored::is_color_element(&node.name)
            && node.children.is_empty()
            && let Some((prefix, local)) = node.text.split_once(':')
            && let Some(canonical) = scope
                .get(prefix)
                .and_then(|uri| stored::canonical_color_prefix(uri))
        {
            node.text = format!("{canonical}:{local}");
        }
        Ok(node)
    }

    fn only(&self, allowed: &[&str]) -> Result<()> {
        ensure!(
            self.attributes.is_empty() && self.text.trim().is_empty(),
            "<{}> has unexpected attributes or text",
            self.name
        );
        ensure!(
            self.children
                .iter()
                .all(|child| allowed.contains(&child.name.as_str())),
            "<{}> has unsupported children",
            self.name
        );
        Ok(())
    }

    fn one(&self, name: &str) -> Result<Option<&Self>> {
        let mut values = self.children.iter().filter(|child| child.name == name);
        let first = values.next();
        ensure!(values.next().is_none(), "<{}> repeats <{name}>", self.name);
        Ok(first)
    }

    fn value(&self) -> Result<&str> {
        ensure!(
            self.attributes.is_empty() && self.children.is_empty(),
            "<{}> is not a scalar",
            self.name
        );
        Ok(&self.text)
    }

    fn number(&self, name: &str) -> Result<u32> {
        self.one(name)?
            .ok_or_else(|| anyhow!("<{}> has no <{name}>", self.name))?
            .value()?
            .parse()
            .map_err(Into::into)
    }
}

fn read_settings(form: &str, attribute_name: &str, require_cells: bool) -> Result<Option<Node>> {
    let document = XmlReader::from_slice(form.as_bytes())?;
    let root = document.root();
    let scope = namespaces(root, &Namespaces::new());
    let mut selected = None;
    let mut matched_attribute = false;
    for attributes in
        selection_elements(root).filter(|node| node.name().local() == stored::ATTRIBUTES)
    {
        let scope = namespaces(attributes, &scope);
        ensure!(
            namespace(attributes, &scope) == Some(FORM_NS),
            "unknown form attribute namespace"
        );
        for attribute_node in selection_elements(attributes).filter(|node| {
            node.name().local() == stored::ATTRIBUTE
                && attribute(node, "name") == Some(attribute_name)
        }) {
            ensure!(!matched_attribute, "duplicate spreadsheet attribute name");
            matched_attribute = true;
            let scope = namespaces(attribute_node, &scope);
            ensure!(
                namespace(attribute_node, &scope) == Some(FORM_NS),
                "unknown form attribute namespace"
            );
            let mut settings_seen = false;
            for settings in selection_elements(attribute_node)
                .filter(|node| node.name().local() == stored::SETTINGS)
            {
                ensure!(!settings_seen, "spreadsheet attribute repeats Settings");
                settings_seen = true;
                let scope = namespaces(settings, &scope);
                fn has_cells(element: &XmlElement, inherited: &Namespaces) -> bool {
                    for item in selection_elements(element) {
                        let scope = namespaces(item, inherited);
                        if item.name().local() != stored::ROW_ITEM
                            || namespace(item, &scope) != Some(SHEET_NS)
                        {
                            continue;
                        }
                        for row in selection_elements(item) {
                            let scope = namespaces(row, &scope);
                            if row.name().local() != stored::ROW
                                || namespace(row, &scope) != Some(SHEET_NS)
                            {
                                continue;
                            }
                            for cell in selection_elements(row) {
                                let scope = namespaces(cell, &scope);
                                if cell.name().local() == stored::CELL
                                    && namespace(cell, &scope) == Some(SHEET_NS)
                                {
                                    return true;
                                }
                            }
                        }
                    }
                    false
                }
                if require_cells && !has_cells(settings, &scope) {
                    continue;
                }
                let valid_type = settings.attributes().iter().any(|a| match a.kind() {
                    AttributeKind::Ordinary(key)
                        if key.local() == stored::TYPE
                            && key
                                .prefix()
                                .and_then(|prefix| scope.get(prefix))
                                .map(String::as_str)
                                == Some(XSI_NS) =>
                    {
                        a.value().split_once(':').is_some_and(|(prefix, name)| {
                            name == stored::DOCUMENT_TYPE
                                && scope.get(prefix).map(String::as_str) == Some(SHEET_NS)
                        })
                    }
                    _ => false,
                });
                let ordinary_attributes = settings
                    .attributes()
                    .iter()
                    .filter(|a| matches!(a.kind(), AttributeKind::Ordinary(_)))
                    .count();
                ensure!(
                    ordinary_attributes == 1,
                    "embedded Settings has unknown attributes"
                );
                ensure!(
                    valid_type && namespace(settings, &scope) == Some(FORM_NS),
                    "unknown embedded spreadsheet Settings type"
                );
                let children = elements(settings)?
                    .into_iter()
                    .map(|child| Node::read(child, &scope))
                    .collect::<Result<Vec<_>>>()?;
                selected = Some(Node {
                    name: "Settings".to_string(),
                    attributes: BTreeMap::new(),
                    children,
                    text: String::new(),
                });
            }
        }
    }
    Ok(selected)
}

pub(super) fn with_text_cells(form: &str, attribute_name: &str) -> Result<Option<String>> {
    let Some(settings) = read_settings(form, attribute_name, true)? else {
        return Ok(None);
    };
    let record = encode(&settings)?;
    validate_record(&settings, &record)?;
    Ok(Some(record))
}

pub(super) fn validate_cell_free_record(form: &str, attribute: &str, record: &str) -> Result<()> {
    let settings = read_settings(form, attribute, false)?
        .ok_or_else(|| anyhow!("could not locate the embedded spreadsheet Settings"))?;
    validate_record(&settings, record)
}

fn validate_record(settings: &Node, record: &str) -> Result<()> {
    let types = [ibcmd_1c_vocab::ConstantValueType::Reference {
        reference: format!("mxl:{}", stored::DOCUMENT_TYPE),
    }];
    let fragment = match ibcmd_form_body::form_body::parse_form_spreadsheet_document_settings(
        record,
        &types,
        &BTreeMap::new(),
    ) {
        Some(ibcmd_form_body::form_body::FormSpreadsheetDocumentSettings::Xml(xml)) => xml,
        Some(ibcmd_form_body::form_body::FormSpreadsheetDocumentSettings::Unsupported {
            diagnostic,
        }) => bail!("compiled embedded spreadsheet rejected: {diagnostic:?}"),
        None => bail!("compiled embedded spreadsheet cannot be read completely"),
    };
    let root = stored::validation_document(&fragment);
    let decoded = XmlReader::from_slice(root.as_bytes())?;
    let decoded = Node::read(decoded.root(), &Namespaces::new())?;
    ensure!(
        decoded.children == settings.children,
        "compiled embedded spreadsheet would change its complete Settings document"
    );
    Ok(())
}

fn encode(settings: &Node) -> Result<String> {
    settings.only(&[
        "languageSettings",
        "columns",
        "rowsItem",
        "templateMode",
        "defaultFormatIndex",
        "height",
        "vgRows",
        "merge",
        stored::LINE,
        "font",
        "format",
    ])?;
    let language = settings
        .one("languageSettings")?
        .ok_or_else(|| anyhow!("spreadsheet has no languageSettings"))?;
    language.only(&["currentLanguage", "defaultLanguage", "languageInfo"])?;
    let current = language
        .one("currentLanguage")?
        .ok_or_else(|| anyhow!("spreadsheet has no currentLanguage"))?
        .value()?;
    let default = language
        .one("defaultLanguage")?
        .ok_or_else(|| anyhow!("spreadsheet has no defaultLanguage"))?
        .value()?;
    let mut language_ids = BTreeSet::new();
    let infos = language
        .children
        .iter()
        .filter(|child| child.name == stored::LANGUAGE_INFO)
        .map(|info| {
            info.only(&["id", "code", "description"])?;
            let id = info
                .one("id")?
                .ok_or_else(|| anyhow!("languageInfo lacks id"))?
                .value()?;
            ensure!(
                !id.is_empty() && language_ids.insert(id),
                "duplicate or empty spreadsheet language id"
            );
            ["id", "code", "description"]
                .into_iter()
                .map(|name| {
                    Ok(format_1c_string(
                        info.one(name)?
                            .ok_or_else(|| anyhow!("languageInfo lacks {name}"))?
                            .value()?,
                    ))
                })
                .collect::<Result<Vec<_>>>()
                .map(|parts| parts.join(","))
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        !infos.is_empty() && language_ids.contains(current) && language_ids.contains(default),
        "spreadsheet names an undeclared language"
    );
    let language = format!(
        "{{{},{},1,{}, {},1}}",
        format_1c_string(current),
        format_1c_string(default),
        infos.len(),
        infos.join(",")
    );
    let column_set = settings
        .one("columns")?
        .ok_or_else(|| anyhow!("spreadsheet has no columns"))?;
    column_set.only(&["size", "formatIndex", stored::COLUMN_ITEM])?;
    let columns = column_set.number("size")?;
    let height = settings.number("height")?;
    ensure!(
        height == settings.number("vgRows")?,
        "spreadsheet vgRows does not match height"
    );
    let mut lines = Vec::new();
    for line in settings
        .children
        .iter()
        .filter(|node| node.name == stored::LINE)
    {
        ensure!(
            lines.len() < stored::MAX_CELL_LINES,
            "too many spreadsheet lines"
        );
        lines.push(cell_line(line)?);
    }
    let fonts = settings
        .children
        .iter()
        .filter(|child| child.name == stored::FONT)
        .map(font)
        .collect::<Result<Vec<_>>>()?;
    let mut number_formats = Vec::new();
    let mut colors = vec![
        stored::DEFAULT_FORM_BACK_COLOR_RECORD.to_owned(),
        stored::DEFAULT_FORM_TEXT_COLOR_RECORD.to_owned(),
    ];
    let formats = settings
        .children
        .iter()
        .filter(|child| child.name == stored::FORMAT)
        .map(|node| {
            format(
                node,
                fonts.len(),
                lines.len(),
                &language_ids,
                &mut number_formats,
                &mut colors,
            )
        })
        .collect::<Result<Vec<_>>>()?;
    let format_ref = |node: &Node| -> Result<u32> {
        let index = node.number("formatIndex")?;
        ensure!(
            (1..=formats.len()).contains(&(index as usize)),
            "column format is outside table"
        );
        Ok(index)
    };
    let column_default = column_set
        .one("formatIndex")?
        .map(|_| format_ref(column_set))
        .transpose()?
        .unwrap_or(0);
    let mut overrides = Vec::new();
    for item in column_set
        .children
        .iter()
        .filter(|node| node.name == stored::COLUMN_ITEM)
    {
        item.only(&["index", "column"])?;
        let index = item.number("index")?;
        ensure!(
            index < columns
                && overrides
                    .last()
                    .is_none_or(|&(previous, _)| index > previous),
            "column index is duplicate, unordered or outside columns"
        );
        let column = item
            .one("column")?
            .ok_or_else(|| anyhow!("columnsItem has no column"))?;
        column.only(&["formatIndex"])?;
        overrides.push((index, format_ref(column)?));
    }
    let default_index = settings.number("defaultFormatIndex")? as usize;
    let default_format = formats
        .get(
            default_index
                .checked_sub(1)
                .ok_or_else(|| anyhow!("default format index is zero"))?,
        )
        .ok_or_else(|| anyhow!("default format index is outside the format table"))?;
    let mut rows = Vec::new();
    let mut previous_row = None;
    for item in settings
        .children
        .iter()
        .filter(|child| child.name == stored::ROW_ITEM)
    {
        item.only(&["index", "row"])?;
        let index = item.number("index")?;
        ensure!(
            index < height && previous_row.is_none_or(|previous| index > previous),
            "duplicate, unordered or out-of-range spreadsheet row"
        );
        previous_row = Some(index);
        let row = item
            .one("row")?
            .ok_or_else(|| anyhow!("rowsItem has no row"))?;
        row.only(&["formatIndex", "c"])?;
        let row_format = row
            .one("formatIndex")?
            .map(|node| node.value()?.parse::<usize>().map_err(anyhow::Error::from))
            .transpose()?
            .unwrap_or(0);
        ensure!(row_format <= formats.len(), "row format is outside table");
        let mut cells = Vec::new();
        let mut next_column = 0;
        for outer in row
            .children
            .iter()
            .filter(|child| child.name == stored::CELL)
        {
            outer.only(&["i", "c"])?;
            let column = outer
                .one("i")?
                .map(|node| node.value()?.parse::<u32>().map_err(anyhow::Error::from))
                .transpose()?
                .unwrap_or(next_column);
            ensure!(
                column >= next_column && column < columns,
                "cell column is duplicate, unordered or outside columns"
            );
            next_column = column
                .checked_add(1)
                .ok_or_else(|| anyhow!("cell column overflow"))?;
            let cell = outer
                .one("c")?
                .ok_or_else(|| anyhow!("cell has no inner c"))?;
            cell.only(stored::ALLOWED_CELL_CHILDREN)?;
            let format = cell
                .one("f")?
                .map(|node| node.value()?.parse::<usize>().map_err(anyhow::Error::from))
                .transpose()?
                .unwrap_or(0);
            ensure!(format <= formats.len(), "cell format is outside table");
            let text = cell
                .one("tl")?
                .ok_or_else(|| anyhow!("embedded cell has no supported localized text"))?;
            let text = localized_text(text, &language_ids)?;
            let detail_ref = cell
                .one(stored::DETAIL_REFERENCE)?
                .map(|_| cell.number(stored::DETAIL_REFERENCE))
                .transpose()?;
            cells.push((
                column,
                stored::text_cell_with_detail_ref(format, &text, detail_ref),
            ));
        }
        rows.push(stored::row(index, row_format, &cells));
    }
    let merges = settings
        .children
        .iter()
        .filter(|child| child.name == stored::MERGE)
        .map(|node| {
            node.only(&["r", "c", "w", "h"])?;
            let row = node.number("r")?;
            let column = node.number("c")?;
            let across = node
                .one("w")?
                .map(|_| node.number("w"))
                .transpose()?
                .unwrap_or(0);
            let down = node
                .one("h")?
                .map(|_| node.number("h"))
                .transpose()?
                .unwrap_or(0);
            let end_column = column
                .checked_add(across)
                .ok_or_else(|| anyhow!("merge overflow"))?;
            let end_row = row
                .checked_add(down)
                .ok_or_else(|| anyhow!("merge overflow"))?;
            ensure!(
                end_column < columns && end_row < height,
                "spreadsheet merge is outside document"
            );
            Ok(format!("{{{column},{row},{end_column},{end_row},0}}"))
        })
        .collect::<Result<Vec<_>>>()?;
    let merges = if merges.is_empty() {
        "{0}".to_string()
    } else {
        format!("{{{},{}}}", merges.len(), merges.join(","))
    };
    let template = match settings.one("templateMode")?.map(Node::value).transpose()? {
        None => false,
        Some(value) => value.parse::<bool>()?,
    };
    Ok(stored::Document {
        language: &language,
        default_format,
        template,
        rows: &rows,
        columns,
        height,
        merges: &merges,
        formats: &formats,
        fonts: &fonts,
    }
    .encode_with_tables(
        &lines,
        column_default,
        &overrides,
        &number_formats,
        &colors[2..],
    ))
}

fn cell_line(node: &Node) -> Result<String> {
    let [style] = node.children.as_slice() else {
        bail!("expected a cell border style");
    };
    ensure!(
        node.text.trim().is_empty()
            && node.attributes.len() == 2
            && style.name == stored::UI_STYLE
            && style.children.is_empty()
            && style.attributes.len() == 1
            && style.attributes.contains_key("xsi:type"),
        "unsupported sheet line descriptor"
    );
    let width = node
        .attributes
        .get("width")
        .ok_or_else(|| anyhow!("missing line width"))?
        .parse()?;
    let gap = node
        .attributes
        .get("gap")
        .ok_or_else(|| anyhow!("missing line gap"))?
        .parse()?;
    stored::cell_line(&style.text, width, gap).ok_or_else(|| anyhow!("unsupported cell line"))
}

fn localized_text(node: &Node, language_ids: &BTreeSet<&str>) -> Result<String> {
    node.only(&["v8:item"])?;
    let values = node
        .children
        .iter()
        .map(|item| {
            item.only(&["v8:lang", "v8:content"])?;
            let lang = item
                .one("v8:lang")?
                .ok_or_else(|| anyhow!("text item has no language"))?
                .value()?;
            ensure!(
                language_ids.contains(lang),
                "cell text names an undeclared language"
            );
            let value = item
                .one("v8:content")?
                .ok_or_else(|| anyhow!("text item has no content"))?
                .value()?;
            Ok(format!(
                "{{{},{}}}",
                format_1c_string(lang),
                format_1c_string(value)
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    if values.is_empty() {
        Ok("{1,0}".to_string())
    } else {
        Ok(format!("{{1,{},{}}}", values.len(), values.join(",")))
    }
}

fn color_slot(value: &str, colors: &mut Vec<String>) -> Result<usize> {
    let record = match stored::parse_color_value(value)
        .ok_or_else(|| anyhow!("unsupported embedded spreadsheet color `{value}`"))?
    {
        stored::ColorValue::Auto => stored::color_auto_record().to_owned(),
        stored::ColorValue::Rgb(r, g, b) => stored::color_rgb_record(r, g, b),
        stored::ColorValue::Style(name) => {
            let item = ibcmd_1c_vocab::style_item::color_by_name(name)
                .ok_or_else(|| anyhow!("unknown style color `{value}`"))?;
            stored::color_style_record(item.code)
        }
        stored::ColorValue::Web(name) => {
            let code = ibcmd_1c_vocab::web_color::by_name(name)
                .ok_or_else(|| anyhow!("unknown web color `{value}`"))?;
            stored::color_web_record(code)
        }
        stored::ColorValue::Windows(name) => {
            let code = ibcmd_1c_vocab::windows_color::by_name(name)
                .ok_or_else(|| anyhow!("unknown windows color `{value}`"))?;
            stored::color_windows_record(code)
        }
        stored::ColorValue::Palette(name) => {
            let index = ibcmd_1c_vocab::palette::index_of(name)
                .ok_or_else(|| anyhow!("unknown palette color `{value}`"))?;
            stored::color_palette_record(index)
        }
    };
    if let Some(existing) = colors.iter().position(|entry| entry == &record) {
        return Ok(existing);
    }
    let index = colors.len();
    colors.push(record);
    Ok(index)
}

fn format(
    node: &Node,
    fonts: usize,
    lines: usize,
    language_ids: &BTreeSet<&str>,
    number_formats: &mut Vec<String>,
    colors: &mut Vec<String>,
) -> Result<String> {
    node.only(stored::ALLOWED_FORMAT_CHILDREN)?;
    let border = node
        .one(stored::BORDER)?
        .map(|_| node.number(stored::BORDER))
        .transpose()?
        .map(|n| n as usize);
    ensure!(
        border.is_none_or(|n| n < lines),
        "format border is outside line table"
    );
    let font = node
        .one(stored::FONT)?
        .map(|value| value.value()?.parse::<usize>().map_err(anyhow::Error::from))
        .transpose()?;
    ensure!(
        font.is_none_or(|font| font < fonts),
        "format font is outside table"
    );
    let border_color = node
        .one(stored::BORDER_COLOR)?
        .map(|value| color_slot(value.value()?, colors))
        .transpose()?;
    let width = node
        .one(stored::WIDTH)?
        .map(|_| node.number(stored::WIDTH))
        .transpose()?;
    let horizontal_alignment = node
        .one(stored::HORIZONTAL_ALIGNMENT)?
        .map(|value| {
            let text = value.value()?;
            stored::horizontal_alignment_code(text)
                .ok_or_else(|| anyhow!("unsupported embedded format horizontalAlignment `{text}`"))
        })
        .transpose()?;
    let vertical_alignment = node
        .one(stored::VERTICAL_ALIGNMENT)?
        .map(|value| {
            let text = value.value()?;
            stored::vertical_alignment_code(text)
                .ok_or_else(|| anyhow!("unsupported embedded format verticalAlignment `{text}`"))
        })
        .transpose()?;
    let back_color = node
        .one(stored::BACK_COLOR)?
        .map(|value| color_slot(value.value()?, colors))
        .transpose()?;
    let text_placement = node
        .one(stored::TEXT_PLACEMENT)?
        .map(|value| {
            let text = value.value()?;
            stored::text_placement_code(text)
                .ok_or_else(|| anyhow!("unsupported embedded format textPlacement `{text}`"))
        })
        .transpose()?;
    let fill = match node.one(stored::FILL_TYPE)?.map(Node::value).transpose()? {
        None => false,
        Some(stored::TEXT_FILL) => true,
        _ => bail!("unsupported embedded format fillType"),
    };
    let number_format = node
        .one(stored::FORMAT)?
        .map(|nested| -> Result<usize> {
            let record = localized_text(nested, language_ids)?;
            if let Some(existing) = number_formats.iter().position(|entry| entry == &record) {
                return Ok(existing);
            }
            let index = number_formats.len();
            number_formats.push(record);
            Ok(index)
        })
        .transpose()?;
    let indent = node
        .one(stored::INDENT)?
        .map(|_| node.number(stored::INDENT))
        .transpose()?;
    let column_size_change = node
        .one(stored::COLUMN_SIZE_CHANGE)?
        .map(|value| {
            let text = value.value()?;
            stored::column_size_change_code(text)
                .ok_or_else(|| anyhow!("unsupported embedded format columnSizeChange `{text}`"))
        })
        .transpose()?;
    Ok(stored::encode_format(&stored::FormatSpec {
        font,
        border,
        border_color,
        width,
        horizontal_alignment,
        vertical_alignment,
        back_color,
        text_placement,
        fill,
        protection: None,
        number_format,
        indent,
        column_size_change,
    }))
}

fn font(node: &Node) -> Result<String> {
    ensure!(
        node.children.is_empty() && node.text.trim().is_empty(),
        "font has content"
    );
    let allowed = [
        "faceName",
        "height",
        "bold",
        "italic",
        "underline",
        "strikeout",
        "kind",
        "scale",
    ];
    ensure!(
        node.attributes.len() == allowed.len()
            && node
                .attributes
                .keys()
                .all(|key| allowed.contains(&key.as_str())),
        "unsupported embedded font attributes"
    );
    let get = |name: &str| {
        node.attributes
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| anyhow!("font lacks {name}"))
    };
    ensure!(
        get("kind")? == stored::ABSOLUTE_FONT,
        "unsupported embedded font kind"
    );
    let height = get("height")?.parse::<f64>()? * 10.0;
    ensure!(
        height.is_finite()
            && height.fract() == 0.0
            && height >= i32::MIN as f64
            && height <= i32::MAX as f64,
        "font height cannot be represented"
    );
    let flag = |name| get(name)?.parse::<bool>().map_err(anyhow::Error::from);
    Ok(stored::absolute_font(
        &format_1c_string(get("faceName")?),
        height as i32,
        flag("bold")?,
        flag("italic")?,
        flag("underline")?,
        flag("strikeout")?,
        get("scale")?.parse()?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> String {
        format!(
            "<Form xmlns=\"{FORM_NS}\" xmlns:mxl=\"{SHEET_NS}\" xmlns:v8=\"{CORE_NS}\" xmlns:xsi=\"{XSI_NS}\">\
             <Attributes><Attribute name=\"Sheet\"><Settings xsi:type=\"mxl:SpreadsheetDocument\">\
             <mxl:languageSettings><mxl:currentLanguage>ru</mxl:currentLanguage><mxl:defaultLanguage>ru</mxl:defaultLanguage>\
             <mxl:languageInfo><mxl:id>ru</mxl:id><mxl:code>Русский</mxl:code><mxl:description>Русский</mxl:description></mxl:languageInfo></mxl:languageSettings>\
             <mxl:columns><mxl:size>2</mxl:size></mxl:columns><mxl:rowsItem><mxl:index>0</mxl:index><mxl:row>\
             <mxl:c><mxl:c><mxl:f>1</mxl:f><mxl:tl><v8:item><v8:lang>ru</v8:lang><v8:content> a &amp; \"b\" </v8:content></v8:item></mxl:tl></mxl:c></mxl:c>\
             </mxl:row></mxl:rowsItem><mxl:templateMode>true</mxl:templateMode><mxl:defaultFormatIndex>1</mxl:defaultFormatIndex><mxl:height>1</mxl:height><mxl:vgRows>1</mxl:vgRows>\
             <mxl:font faceName=\"Arial\" height=\"10\" bold=\"false\" italic=\"false\" underline=\"false\" strikeout=\"false\" kind=\"Absolute\" scale=\"100\"/>\
             <mxl:format><mxl:font>0</mxl:font><mxl:fillType>Text</mxl:fillType></mxl:format>\
             </Settings></Attribute></Attributes></Form>"
        )
    }

    #[test]
    fn sparse_columns_keep_order_widths_and_optional_default() {
        let first = "<mxl:columnsItem><mxl:index>0</mxl:index><mxl:column><mxl:formatIndex>1</mxl:formatIndex></mxl:column></mxl:columnsItem>";
        let last = first.replace(">0<", ">3<").replace(">1<", ">2<");
        let input = form()
            .replace("<mxl:size>2</mxl:size>", &format!("<mxl:size>4</mxl:size>{first}{last}"))
            .replace("<mxl:f>1", "<mxl:f>3")
            .replace("<mxl:defaultFormatIndex>1", "<mxl:defaultFormatIndex>3")
            .replace("<mxl:format>", "<mxl:format><mxl:width>72</mxl:width></mxl:format><mxl:format><mxl:width>120</mxl:width></mxl:format><mxl:format>");
        for default in [0, 1] {
            let xml = if default == 0 {
                input.clone()
            } else {
                input.replace(
                    "<mxl:size>",
                    "<mxl:formatIndex>1</mxl:formatIndex><mxl:size>",
                )
            };
            let record = with_text_cells(&xml, "Sheet").unwrap().unwrap();
            assert!(record.contains(&format!(
                "{{4,{default},00000000-0000-0000-0000-000000000000,2,0,1,3,2}}"
            )));
        }
        for bad in [
            input.replace(&last, first),
            input.replace(&format!("{first}{last}"), &format!("{last}{first}")),
            input.replace("<mxl:index>3", "<mxl:index>4"),
            input.replace("<mxl:formatIndex>2", "<mxl:formatIndex>4"),
            input.replace("<mxl:formatIndex>2", "<mxl:formatIndex>0"),
            input.replace("<mxl:column>", "<mxl:column><mxl:unknown/>"),
            input.replace("</mxl:columns>", "<mxl:unknown/></mxl:columns>"),
        ] {
            assert!(with_text_cells(&bad, "Sheet").is_err());
        }
    }

    #[test]
    fn localized_text_keeps_spaces_entities_and_quotes() {
        let record = with_text_cells(&form(), "Sheet").unwrap().unwrap();
        assert!(
            record.contains("{16,1,{1,1,{\"ru\",\" a & \"\"b\"\" \"}},0}"),
            "{record}"
        );
        let alias = form()
            .replace("mxl:", "sheet:")
            .replace("xmlns:mxl=", "xmlns:sheet=");
        assert_eq!(with_text_cells(&alias, "Sheet").unwrap(), Some(record));
    }

    #[test]
    fn cell_line_roundtrips_only_with_a_matching_format_reference() {
        let input = form().replace("<Form ", r#"<Form xmlns:ui="http://v8.1c.ru/8.1/data/ui" "#)
            .replace("<mxl:font faceName", r#"<mxl:line width="1" gap="false"><ui:style xsi:type="ui:SpreadsheetDocumentCellLineType">Solid</ui:style></mxl:line><mxl:font faceName"#)
            .replace("<mxl:fillType>", "<mxl:border>0</mxl:border><mxl:fillType>");
        let value = with_text_cells(&input, "Sheet").unwrap().unwrap();
        assert!(value.contains(&stored::cell_line("Solid", 1, false).unwrap()));
        for wrong in [
            input.replace("data/ui", "data/foreign"),
            input.replace("Solid", "OtherStyle"),
            input.replace(
                "ui:SpreadsheetDocumentCellLineType",
                "mxl:SpreadsheetDocumentCellLineType",
            ),
            input.replace("<mxl:border>0", "<mxl:border>1"),
            input.replace("<mxl:border>0</mxl:border>", ""),
        ] {
            assert!(with_text_cells(&wrong, "Sheet").is_err());
        }
    }

    #[test]
    fn duplicate_languages_rows_and_settings_refuse() {
        let source = form();
        let language = source
            .split_once("<mxl:languageInfo>")
            .unwrap()
            .1
            .split_once("</mxl:languageInfo>")
            .unwrap()
            .0;
        let row = source
            .split_once("<mxl:rowsItem>")
            .unwrap()
            .1
            .split_once("</mxl:rowsItem>")
            .unwrap()
            .0;
        for xml in [
            source.replace(
                "</mxl:languageInfo>",
                &format!("</mxl:languageInfo><mxl:languageInfo>{language}</mxl:languageInfo>"),
            ),
            source.replace(
                &format!("<mxl:languageInfo>{language}</mxl:languageInfo>"),
                "",
            ),
            source.replace("<mxl:currentLanguage>ru", "<mxl:currentLanguage>en"),
            source.replace(
                "</mxl:rowsItem>",
                &format!("</mxl:rowsItem><mxl:rowsItem>{row}</mxl:rowsItem>"),
            ),
            source.replace("</Settings>", "</Settings><Settings/>"),
            source.replace("</Attribute>", "</Attribute><Attribute name=\"Sheet\"/>"),
        ] {
            assert!(
                with_text_cells(&xml, "Sheet").is_err(),
                "duplicate/undeclared content accepted"
            );
        }
        let out_of_order = source
            .replace("<mxl:height>1", "<mxl:height>2")
            .replace("<mxl:vgRows>1", "<mxl:vgRows>2")
            .replace("<mxl:index>0", "<mxl:index>1")
            .replace(
                "</mxl:rowsItem>",
                &format!("</mxl:rowsItem><mxl:rowsItem>{row}</mxl:rowsItem>"),
            );
        assert!(with_text_cells(&out_of_order, "Sheet").is_err());
    }

    #[test]
    fn comments_outside_cell_settings_do_not_change_existing_empty_cohorts() {
        let xml = format!(
            "<Form xmlns=\"{FORM_NS}\"><!--existing form comment--><Attributes><Attribute name=\"Sheet\"><Settings/></Attribute></Attributes></Form>"
        );
        assert_eq!(with_text_cells(&xml, "Sheet").unwrap(), None);
    }

    #[test]
    fn merge_columns_are_not_cells_in_the_existing_named_area_cohort() {
        let xml = format!(
            "<Form xmlns=\"{FORM_NS}\" xmlns:mxl=\"{SHEET_NS}\" xmlns:xsi=\"{XSI_NS}\"><Attributes><Attribute name=\"Sheet\"><Settings xsi:type=\"mxl:SpreadsheetDocument\">\
             <mxl:rowsItem><mxl:index>0</mxl:index><mxl:row><mxl:empty>true</mxl:empty></mxl:row></mxl:rowsItem>\
             <mxl:merge><mxl:r>0</mxl:r><mxl:c>0</mxl:c><mxl:w>1</mxl:w></mxl:merge>\
             <mxl:namedItem xsi:type=\"mxl:NamedItemCells\"><mxl:name>Area</mxl:name><mxl:area><mxl:type>Rectangle</mxl:type><mxl:beginRow>0</mxl:beginRow><mxl:endRow>1</mxl:endRow><mxl:beginColumn>0</mxl:beginColumn><mxl:endColumn>1</mxl:endColumn></mxl:area></mxl:namedItem>\
             </Settings></Attribute></Attributes></Form>"
        );
        assert_eq!(with_text_cells(&xml, "Sheet").unwrap(), None);
    }

    #[test]
    fn an_unused_font_table_entry_is_not_silently_dropped() {
        let source = form();
        let begin = source.find("<mxl:font ").unwrap();
        let end = begin + source[begin..].find("/>").unwrap() + 2;
        let font = &source[begin..end];
        let xml = source.replace(font, &format!("{font}{font}"));
        assert!(with_text_cells(&xml, "Sheet").is_err());
    }

    #[test]
    fn unclassified_cell_content_and_wrong_namespaces_refuse() {
        for (before, after) in [
            ("<mxl:f>1</mxl:f>", "<mxl:f>1</mxl:f><mxl:v>7</mxl:v>"),
            ("<mxl:f>1</mxl:f>", "<mxl:f>1</mxl:f><mxl:f>1</mxl:f>"),
            ("<mxl:tl>", "<mxl:tl extra=\"lost\">"),
            ("<mxl:c><mxl:c>", "<mxl:c><mxl:i>2</mxl:i><mxl:c>"),
            ("<mxl:f>1</mxl:f>", "<mxl:f>2</mxl:f>"),
            ("<mxl:defaultFormatIndex>1", "<mxl:defaultFormatIndex>0"),
            ("<mxl:font>0</mxl:font>", "<mxl:font>1</mxl:font>"),
            ("<mxl:vgRows>1", "<mxl:vgRows>2"),
            ("<v8:content>", "<v8:content xmlns:v8=\"urn:wrong\">"),
            ("<v8:lang>ru</v8:lang>", "<v8:lang>fr</v8:lang>"),
            ("<mxl:tl>", "<mxl:tl xmlns:mxl=\"urn:wrong\">"),
            (
                "xsi:type=\"mxl:SpreadsheetDocument\"",
                "xsi:type=\"mxl:SpreadsheetDocument\" extra=\"lost\"",
            ),
            ("<mxl:format>", "<mxl:format extra=\"lost\">"),
            ("<mxl:fillType>Text", "<mxl:fillType>Parameter"),
            ("kind=\"Absolute\"", "kind=\"Unknown\""),
            ("scale=\"100\"", "scale=\"100\" extra=\"lost\""),
            ("<mxl:tl>", "<mxl:tl><!-- lost -->"),
        ] {
            let xml = form().replace(before, after);
            assert!(
                with_text_cells(&xml, "Sheet").is_err(),
                "accepted loss: {before} -> {after}"
            );
        }
    }

    #[test]
    fn extended_format_children_and_cell_detail_reference_round_trip_with_native_masks() {
        let style_ns = stored::STYLE_COLOR_NAMESPACE;
        let web_ns = stored::WEB_COLOR_NAMESPACE;
        let win_ns = stored::WIN_COLOR_NAMESPACE;
        let ui_ns = stored::UI_NAMESPACE;
        let xml = format!(
            "<Form xmlns=\"{FORM_NS}\" xmlns:mxl=\"{SHEET_NS}\" xmlns:v8=\"{CORE_NS}\" xmlns:v8ui=\"{ui_ns}\" xmlns:style=\"{style_ns}\" xmlns:web=\"{web_ns}\" xmlns:win=\"{win_ns}\" xmlns:xsi=\"{XSI_NS}\">\
             <Attributes><Attribute name=\"Sheet\"><Settings xsi:type=\"mxl:SpreadsheetDocument\">\
             <mxl:languageSettings><mxl:currentLanguage>ru</mxl:currentLanguage><mxl:defaultLanguage>ru</mxl:defaultLanguage>\
             <mxl:languageInfo><mxl:id>ru</mxl:id><mxl:code>Русский</mxl:code><mxl:description>Русский</mxl:description></mxl:languageInfo></mxl:languageSettings>\
             <mxl:columns><mxl:size>2</mxl:size></mxl:columns>\
             <mxl:rowsItem><mxl:index>0</mxl:index><mxl:row>\
             <mxl:c><mxl:c><mxl:f>1</mxl:f><mxl:tl><v8:item><v8:lang>ru</v8:lang><v8:content>Header</v8:content></v8:item></mxl:tl></mxl:c></mxl:c>\
             <mxl:c><mxl:c><mxl:f>2</mxl:f><mxl:tl><v8:item><v8:lang>ru</v8:lang><v8:content>Amount</v8:content></v8:item></mxl:tl><mxl:r>0</mxl:r></mxl:c></mxl:c>\
             </mxl:row></mxl:rowsItem>\
             <mxl:defaultFormatIndex>3</mxl:defaultFormatIndex><mxl:height>1</mxl:height><mxl:vgRows>1</mxl:vgRows>\
             <mxl:line width=\"1\" gap=\"false\"><v8ui:style xsi:type=\"v8ui:SpreadsheetDocumentCellLineType\">Solid</v8ui:style></mxl:line>\
             <mxl:font faceName=\"Arial\" height=\"10\" bold=\"true\" italic=\"false\" underline=\"false\" strikeout=\"false\" kind=\"Absolute\" scale=\"100\"/>\
             <mxl:format><mxl:font>0</mxl:font><mxl:border>0</mxl:border><mxl:borderColor>style:ReportLineColor</mxl:borderColor><mxl:width>96</mxl:width><mxl:verticalAlignment>Top</mxl:verticalAlignment><mxl:backColor>style:ReportHeaderBackColor</mxl:backColor><mxl:textPlacement>Wrap</mxl:textPlacement><mxl:columnSizeChange>QuickChange</mxl:columnSizeChange></mxl:format>\
             <mxl:format><mxl:font>0</mxl:font><mxl:border>0</mxl:border><mxl:borderColor>#112233</mxl:borderColor><mxl:width>96</mxl:width><mxl:horizontalAlignment>Right</mxl:horizontalAlignment><mxl:verticalAlignment>Center</mxl:verticalAlignment><mxl:backColor>web:AliceBlue</mxl:backColor><mxl:textPlacement>Cut</mxl:textPlacement><mxl:format><v8:item><v8:lang>ru</v8:lang><v8:content>ЧЦ=15; ЧДЦ=2</v8:content></v8:item></mxl:format><mxl:indent>2</mxl:indent><mxl:columnSizeChange>Normal</mxl:columnSizeChange></mxl:format>\
             <mxl:format><mxl:borderColor>auto</mxl:borderColor><mxl:width>72</mxl:width><mxl:horizontalAlignment>Left</mxl:horizontalAlignment><mxl:verticalAlignment>Bottom</mxl:verticalAlignment><mxl:backColor>win:WindowBackground</mxl:backColor><mxl:textPlacement>Block</mxl:textPlacement><mxl:indent>0</mxl:indent></mxl:format>\
             </Settings></Attribute></Attributes></Form>"
        );
        let record = with_text_cells(&xml, "Sheet").unwrap().unwrap();
        // Exact native 8.3.27.2214 format masks & cell detail ref record:
        assert!(
            record.contains("{8589953727,0,0,0,0,0,2,96,0,3,3,1}"),
            "{record}"
        );
        assert!(
            record.contains("{9680473023,0,0,0,0,0,4,96,2,24,5,1,0,2,0}"),
            "{record}"
        );
        assert!(
            record.contains("{20,2,{\"#\",3031edd8-c3df-47b2-98ca-47f628d4ec18,{0}},{1,1,{\"ru\",\"Amount\"}},0}"),
            "{record}"
        );

        // Invalid enum/color values are refused.
        for bad in [
            xml.replace("style:ReportLineColor", "style:NoSuchColor"),
            xml.replace("web:AliceBlue", "web:NoSuchWebColor"),
            xml.replace("win:WindowBackground", "win:NoSuchWinColor"),
            xml.replace("#112233", "#1122ZZ"),
            xml.replace(
                "<mxl:horizontalAlignment>Right",
                "<mxl:horizontalAlignment>Diagonal",
            ),
            xml.replace(
                "<mxl:verticalAlignment>Top",
                "<mxl:verticalAlignment>Middle",
            ),
            xml.replace("<mxl:textPlacement>Wrap", "<mxl:textPlacement>Overflow"),
            xml.replace(
                "<mxl:columnSizeChange>QuickChange",
                "<mxl:columnSizeChange>Frozen",
            ),
        ] {
            assert!(with_text_cells(&bad, "Sheet").is_err());
        }
    }
}
