use crate::inventory::{NamespaceScope, children, leaf_text};
use ibcmd_xml::XmlElement;

pub(crate) const MXL_NAMESPACE: &str = "http://v8.1c.ru/8.2/data/spreadsheet";
const DCS_NAMESPACE: &str = "http://v8.1c.ru/8.1/data-composition-system/schema";
const DCS_SETTINGS_NAMESPACE: &str = "http://v8.1c.ru/8.1/data-composition-system/settings";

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
    pub spreadsheet: Option<TemplateElement<'a>>,
    pub fields: Vec<(String, TemplateElement<'a>)>,
}

pub(crate) struct TemplateElement<'a> {
    pub element: &'a XmlElement,
    pub scope: NamespaceScope<'a>,
}

impl<'a> TemplateElement<'a> {
    pub(crate) fn children(&self, namespace: &'static str) -> impl Iterator<Item = Self> + '_ {
        children(self.element)
            .filter(move |element| self.scope.matches(element, Some(namespace)))
            .map(|element| Self {
                element,
                scope: self.scope.with_element(element),
            })
    }

    pub(crate) fn child(&self, namespace: &'static str, name: &str) -> Option<Self> {
        self.children(namespace)
            .find(|child| child.element.name().local() == name)
    }
}

pub(crate) fn fields(root: &XmlElement) -> Result<TemplateFields<'_>, TemplateProblem> {
    let scope = NamespaceScope::default();
    let parsed = TemplateElement {
        element: root,
        scope: scope.with_element(root),
    };
    let (spreadsheet, fields) = match root.name().local() {
        "document" if scope.matches(root, Some(MXL_NAMESPACE)) => {
            let fields = spreadsheet_fields(&parsed)?;
            (Some(parsed), fields)
        }
        "DataCompositionSchema" if scope.matches(root, Some(DCS_NAMESPACE)) => {
            (None, composition_fields(&parsed)?)
        }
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

fn spreadsheet_fields<'a>(
    root: &TemplateElement<'a>,
) -> Result<Vec<(String, TemplateElement<'a>)>, TemplateProblem> {
    let mut fields = Vec::new();
    for entry in root
        .children(MXL_NAMESPACE)
        .filter(|item| item.element.name().local() == "rowsItem")
    {
        let row = entry
            .child(MXL_NAMESPACE, "row")
            .ok_or_else(|| "spreadsheet row is missing".to_owned())?;
        let row_index =
            index(&entry, "index")?.ok_or_else(|| "spreadsheet row has no index".to_owned())?;
        let last = index(&entry, "indexTo")?.unwrap_or(row_index);
        let mut column = 0usize;
        for outer in row
            .children(MXL_NAMESPACE)
            .filter(|item| item.element.name().local() == "c")
        {
            column = index(&outer, "i")?.unwrap_or(column);
            let cell = outer
                .child(MXL_NAMESPACE, "c")
                .ok_or_else(|| "spreadsheet cell is missing".to_owned())?;
            // Parameter fill publishes the parameter reference. EDT may
            // retain a localized editor placeholder that never reaches CFE.
            let text = cell
                .child(MXL_NAMESPACE, "parameter")
                .is_none()
                .then(|| cell.child(MXL_NAMESPACE, "tl"))
                .flatten();
            let note = cell
                .child(MXL_NAMESPACE, "note")
                .and_then(|note| localized_value(&note, MXL_NAMESPACE, "text"));
            if last != row_index && (text.is_some() || note.is_some()) {
                return Err(TemplateProblem::Unsupported(
                    "repeated spreadsheet rows with translatable text require individual row addresses",
                ));
            }
            if let Some(text) = text {
                fields.push((format!("Row.{row_index}.Cell.{column}.Content"), text));
            }
            if let Some(note) = note {
                fields.push((
                    format!("Row.{row_index}.Cell.{column}.NoteDrawing.Content"),
                    note,
                ));
            }
            column = column
                .checked_add(1)
                .ok_or_else(|| "spreadsheet column index overflow".to_owned())?;
        }
    }
    for (index, drawing) in root
        .children(MXL_NAMESPACE)
        .filter(|item| item.element.name().local() == "drawing")
        .enumerate()
    {
        if let Some(kind) = drawing.child(MXL_NAMESPACE, "drawingType")
            && leaf_text(kind.element)? == "Text"
            && let Some(text) = localized_value(&drawing, MXL_NAMESPACE, "text")
        {
            fields.push((format!("Drawings.{index}.Content"), text));
        }
    }
    for (index, format) in root
        .children(MXL_NAMESPACE)
        .filter(|item| item.element.name().local() == "format")
        .enumerate()
    {
        // The format table is one-based. Language Tool uses the same context
        // key for displaying and editing a value with this format.
        for name in ["format", "editFormat"] {
            if let Some(value) = localized_value(&format, MXL_NAMESPACE, name) {
                fields.push((format!("Formats.{}.Content", index + 1), value));
            }
        }
    }
    Ok(fields)
}

fn index(element: &TemplateElement<'_>, tag: &str) -> Result<Option<usize>, String> {
    element
        .child(MXL_NAMESPACE, tag)
        .map(|value| {
            leaf_text(value.element)?
                .trim()
                .parse()
                .map_err(|_| format!("invalid spreadsheet index {tag}"))
        })
        .transpose()
}

fn composition_fields<'a>(
    root: &TemplateElement<'a>,
) -> Result<Vec<(String, TemplateElement<'a>)>, TemplateProblem> {
    let mut fields = Vec::new();
    for element in root.children(DCS_NAMESPACE) {
        match element.element.name().local() {
            "dataSet" => composition_dataset_fields(element, &mut fields)?,
            "parameter" => {
                if let Some((name, title)) =
                    named_property(&element, DCS_NAMESPACE, "name", "title")?
                {
                    fields.push((format!("Parameter.{name}.Title.Content"), title));
                }
            }
            "calculatedField" => {
                if let Some((name, title)) =
                    named_property(&element, DCS_NAMESPACE, "dataPath", "title")?
                {
                    fields.push((format!("Calc.{name}.Title.Content"), title));
                }
            }
            "settingsVariant" => {
                if let Some((name, title)) =
                    named_property(&element, DCS_SETTINGS_NAMESPACE, "name", "presentation")?
                {
                    fields.push((format!("Variant.{name}.Presentation.Content"), title));
                }
            }
            _ => (),
        }
    }
    Ok(fields)
}

fn composition_dataset_fields<'a>(
    dataset: TemplateElement<'a>,
    fields: &mut Vec<(String, TemplateElement<'a>)>,
) -> Result<(), TemplateProblem> {
    let mut pending = vec![(dataset, "DataSet".to_owned())];
    while let Some((dataset, parent_key)) = pending.pop() {
        let Some(name) = dataset.child(DCS_NAMESPACE, "name") else {
            if nested_dataset_has_localized_title(&dataset) {
                return Err(TemplateProblem::Unsupported(
                    "localized union member requires a named data set",
                ));
            }
            continue;
        };
        let dataset_key = format!("{parent_key}.{}", leaf_text(name.element)?);
        for field in dataset
            .children(DCS_NAMESPACE)
            .filter(|item| item.element.name().local() == "field")
        {
            let (kind, identifier) =
                if field
                    .scope
                    .has_type(field.element, DCS_NAMESPACE, "DataSetFieldFolder")
                {
                    ("Folder", "dataPath")
                } else {
                    ("Field", "field")
                };
            if let Some((name, title)) = named_property(&field, DCS_NAMESPACE, identifier, "title")?
            {
                fields.push((format!("{dataset_key}.{kind}.{name}.Title.Content"), title));
            }
        }

        let union = dataset
            .scope
            .has_type(dataset.element, DCS_NAMESPACE, "DataSetUnion");
        for member in dataset
            .children(DCS_NAMESPACE)
            .filter(|child| child.element.name().local() == "item")
        {
            if union
                && member.child(DCS_NAMESPACE, "name").is_some()
                && ["DataSetObject", "DataSetQuery", "DataSetUnion"]
                    .iter()
                    .any(|kind| member.scope.has_type(member.element, DCS_NAMESPACE, kind))
            {
                pending.push((member, dataset_key.clone()));
            } else if dataset_has_localized_title(&member)
                || nested_dataset_has_localized_title(&member)
            {
                return Err(TemplateProblem::Unsupported(
                    "localized union member has no recognized data set type or name",
                ));
            }
        }
    }
    Ok(())
}

fn dataset_has_localized_title(dataset: &TemplateElement<'_>) -> bool {
    dataset.children(DCS_NAMESPACE).any(|field| {
        field.element.name().local() == "field"
            && localized_value(&field, DCS_NAMESPACE, "title").is_some()
    })
}

fn nested_dataset_has_localized_title(dataset: &TemplateElement<'_>) -> bool {
    let is_member = |child: &TemplateElement<'_>| child.element.name().local() == "item";
    let mut pending = dataset
        .children(DCS_NAMESPACE)
        .filter(is_member)
        .collect::<Vec<_>>();
    while let Some(member) = pending.pop() {
        if dataset_has_localized_title(&member) {
            return true;
        }
        pending.extend(member.children(DCS_NAMESPACE).filter(is_member));
    }
    false
}

fn localized_value<'a>(
    node: &TemplateElement<'a>,
    namespace: &'static str,
    value_tag: &str,
) -> Option<TemplateElement<'a>> {
    node.child(namespace, value_tag)
        .filter(|value| children(value.element).any(|item| item.name().local() == "item"))
}

fn named_property<'a>(
    node: &TemplateElement<'a>,
    namespace: &'static str,
    name_tag: &str,
    value_tag: &str,
) -> Result<Option<(String, TemplateElement<'a>)>, String> {
    let Some(value) = localized_value(node, namespace, value_tag) else {
        return Ok(None);
    };
    let name = node
        .child(namespace, name_tag)
        .ok_or_else(|| format!("localized property has no {name_tag}"))?;
    Ok(Some((leaf_text(name.element)?, value)))
}
