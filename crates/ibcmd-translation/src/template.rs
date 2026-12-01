use crate::inventory::{child, children, leaf_text};
use ibcmd_xml::{AttributeKind, XmlElement};

const MXL_NAMESPACE: &str = "http://v8.1c.ru/8.2/data/spreadsheet";
const DCS_NAMESPACE: &str = "http://v8.1c.ru/8.1/data-composition-system/schema";

#[derive(Debug)]
pub(crate) enum TemplateProblem {
    Read(String),
    Unsupported(&'static str),
}

impl From<String> for TemplateProblem {
    fn from(message: String) -> Self {
        Self::Read(message)
    }
}

impl std::fmt::Display for TemplateProblem {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(message) => output.write_str(message),
            Self::Unsupported(message) => output.write_str(message),
        }
    }
}

pub(crate) struct TemplateFields<'a> {
    pub spreadsheet: bool,
    pub fields: Vec<(String, &'a XmlElement)>,
}

pub(crate) fn fields(root: &XmlElement) -> Result<TemplateFields<'_>, TemplateProblem> {
    let namespace = root.attributes().iter().find_map(|attribute| {
        if let AttributeKind::Namespace(prefix) = attribute.kind()
            && prefix.as_deref() == root.name().prefix()
        {
            return Some(attribute.value());
        }
        None
    });
    let (spreadsheet, fields) = match (root.name().local(), namespace) {
        ("document", Some(MXL_NAMESPACE)) => (true, spreadsheet_fields(root)?),
        ("DataCompositionSchema", Some(DCS_NAMESPACE)) => (false, composition_fields(root)?),
        _ => {
            return Err(TemplateProblem::Unsupported(
                "template is not a supported XML spreadsheet or data composition schema",
            ));
        }
    };
    Ok(TemplateFields {
        spreadsheet,
        fields,
    })
}

fn spreadsheet_fields(root: &XmlElement) -> Result<Vec<(String, &XmlElement)>, TemplateProblem> {
    let mut fields = Vec::new();
    for entry in children(root).filter(|item| item.name().local() == "rowsItem") {
        let row = child(entry, "row").ok_or_else(|| "spreadsheet row is missing".to_owned())?;
        let row_index =
            index(entry, "index")?.ok_or_else(|| "spreadsheet row has no index".to_owned())?;
        let last = index(entry, "indexTo")?.unwrap_or(row_index);
        let mut column = 0usize;
        for outer in children(row).filter(|item| item.name().local() == "c") {
            column = index(outer, "i")?.unwrap_or(column);
            let cell = child(outer, "c").ok_or_else(|| "spreadsheet cell is missing".to_owned())?;
            if let Some(text) = child(cell, "tl") {
                if last != row_index {
                    return Err(TemplateProblem::Unsupported(
                        "repeated spreadsheet rows with translatable text require individual row addresses",
                    ));
                }
                fields.push((format!("Row.{row_index}.Cell.{column}.Content"), text));
            }
            column = column
                .checked_add(1)
                .ok_or_else(|| "spreadsheet column index overflow".to_owned())?;
        }
    }
    Ok(fields)
}

fn index(element: &XmlElement, tag: &str) -> Result<Option<usize>, String> {
    child(element, tag)
        .map(|value| {
            leaf_text(value)?
                .trim()
                .parse()
                .map_err(|_| format!("invalid spreadsheet index {tag}"))
        })
        .transpose()
}

fn composition_fields(root: &XmlElement) -> Result<Vec<(String, &XmlElement)>, String> {
    let mut fields = Vec::new();
    for element in children(root) {
        match element.name().local() {
            "dataSet" => {
                let Some(name) = child(element, "name") else {
                    continue;
                };
                let dataset = leaf_text(name)?;
                for field in children(element).filter(|item| item.name().local() == "field") {
                    if let Some((name, title)) = named_property(field, "field", "title")? {
                        fields.push((
                            format!("DataSet.{dataset}.Field.{name}.Title.Content"),
                            title,
                        ));
                    }
                }
            }
            "parameter" => {
                if let Some((name, title)) = named_property(element, "name", "title")? {
                    fields.push((format!("Parameter.{name}.Title.Content"), title));
                }
            }
            "settingsVariant" => {
                if let Some((name, title)) = named_property(element, "name", "presentation")? {
                    fields.push((format!("Variant.{name}.Presentation.Content"), title));
                }
            }
            _ => (),
        }
    }
    Ok(fields)
}

fn named_property<'a>(
    node: &'a XmlElement,
    name_tag: &str,
    value_tag: &str,
) -> Result<Option<(String, &'a XmlElement)>, String> {
    let Some(value) = child(node, value_tag) else {
        return Ok(None);
    };
    if !children(value).any(|item| item.name().local() == "item") {
        return Ok(None);
    }
    let name =
        child(node, name_tag).ok_or_else(|| format!("localized property has no {name_tag}"))?;
    Ok(Some((leaf_text(name)?, value)))
}
