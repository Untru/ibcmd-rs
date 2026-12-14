use crate::inventory::{DESIGNER_DATA_CORE, NamespaceScope, children, leaf_text};
use ibcmd_xml::XmlElement;

pub(crate) const MXL_NAMESPACE: &str = "http://v8.1c.ru/8.2/data/spreadsheet";
const DCS_CORE_NAMESPACE: &str = "http://v8.1c.ru/8.1/data-composition-system/core";
const DCS_AREA_NAMESPACE: &str = "http://v8.1c.ru/8.1/data-composition-system/area-template";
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
    pub is_format: bool,
}

impl<'a> TemplateElement<'a> {
    pub(crate) fn children(&self, namespace: &'static str) -> impl Iterator<Item = Self> + '_ {
        children(self.element)
            .filter(move |element| self.scope.matches(element, Some(namespace)))
            .map(|element| Self {
                element,
                scope: self.scope.with_element(element),
                is_format: false,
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
        is_format: false,
    };
    let (spreadsheet, fields) = match root.name().local() {
        "document" if scope.matches(root, Some(MXL_NAMESPACE)) => {
            let fields = spreadsheet_fields(&parsed)?;
            (Some(parsed), fields)
        }
        "DataCompositionSchema" if scope.matches(root, Some(DCS_NAMESPACE)) => {
            (None, composition_fields(parsed)?)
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
        // key for display format, edit format and mask. An explicitly empty
        // format is addressable even without an inline language entry.
        let slots = ["format", "editFormat", "mask"].map(|name| format.child(MXL_NAMESPACE, name));
        // Empty siblings must not receive the display format's source fallback.
        let populated = |slot: &TemplateElement<'_>| children(slot.element).next().is_some();
        let has_content = slots.iter().flatten().any(populated);
        for value in slots.into_iter().flatten() {
            if !has_content || populated(&value) {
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
    root: TemplateElement<'a>,
) -> Result<Vec<(String, TemplateElement<'a>)>, TemplateProblem> {
    let mut fields = Vec::new();
    let mut pending = vec![(String::new(), root)];
    while let Some((key, node)) = pending.pop() {
        let parent = node.element.name().local();
        for ns in [
            DCS_NAMESPACE,
            DCS_SETTINGS_NAMESPACE,
            DCS_CORE_NAMESPACE,
            DCS_AREA_NAMESPACE,
        ] {
            // Language Tool indexes a feature's entire list, including untranslated siblings.
            let mut indices = std::collections::BTreeMap::new();
            for mut child in node.children(ns) {
                let tag = child.element.name().local();
                let next = indices.entry(tag).or_insert(0usize);
                let index = *next;
                *next += 1;
                let suffix = match (ns, tag) {
                    (DCS_NAMESPACE, "dataSet") => {
                        composition_dataset_fields(child, format!("{key}DataSet"), &mut pending)?;
                        continue;
                    }
                    // An area template's parameter binds an expression, not a schema caption.
                    (DCS_NAMESPACE, "parameter")
                        if matches!(parent, "DataCompositionSchema" | "schema") =>
                    {
                        named_key(&child, ns, "name", "Parameter")?
                    }
                    (DCS_NAMESPACE, "calculatedField") => {
                        named_key(&child, ns, "dataPath", "Calc")?
                    }
                    (DCS_NAMESPACE, "settingsVariant") => {
                        named_key(&child, DCS_SETTINGS_NAMESPACE, "name", "Variant")?
                    }
                    (DCS_NAMESPACE, "nestedSchema") => named_key(&child, ns, "name", "DCS")?,
                    (DCS_NAMESPACE, "schema") => "Schema.".into(),
                    (DCS_NAMESPACE, "template") if parent == "template" => "Template.".into(),
                    (DCS_NAMESPACE, "template") => named_key(&child, ns, "name", "Template")?,
                    (DCS_NAMESPACE, "expression" | "presentationExpression") => {
                        let property = if tag == "expression" {
                            "Expression"
                        } else {
                            "PresentationExpression"
                        };
                        fields.push((format!("{key}Expr.{property}"), child));
                        continue;
                    }
                    (DCS_NAMESPACE, "availableValue") => format!("AvailableValues.{index}."),
                    (DCS_NAMESPACE, "inputParameters") => "InputParameters.".into(),
                    (DCS_NAMESPACE | DCS_SETTINGS_NAMESPACE, "appearance") => "Appearance.".into(),
                    (DCS_SETTINGS_NAMESPACE, "settings") => "Settings.".into(),
                    (DCS_SETTINGS_NAMESPACE, "selection") => "Selection.".into(),
                    (DCS_SETTINGS_NAMESPACE, "filter") => "Filter.".into(),
                    (DCS_SETTINGS_NAMESPACE, "conditionalAppearance") => {
                        "ConditionalAppearance.".into()
                    }
                    (DCS_SETTINGS_NAMESPACE, "outputParameters") => "OutputParameters.".into(),
                    (DCS_SETTINGS_NAMESPACE, "dataParameters") => "DataParameters.".into(),
                    (DCS_SETTINGS_NAMESPACE, "userFields") => String::new(),
                    (DCS_SETTINGS_NAMESPACE, "cases") => "Variants.".into(),
                    (DCS_SETTINGS_NAMESPACE, "row") => format!("Rows.{index}."),
                    (DCS_SETTINGS_NAMESPACE, "column") => format!("Columns.{index}."),
                    (DCS_SETTINGS_NAMESPACE, "series") => format!("Series.{index}."),
                    (DCS_SETTINGS_NAMESPACE, "point") => format!("Points.{index}."),
                    (DCS_SETTINGS_NAMESPACE, "item") if parent == "userFields" => {
                        named_key(&child, ns, "dataPath", "UserField")?
                    }
                    (DCS_SETTINGS_NAMESPACE, "item") => settings_item_key(&child, index)?,
                    (DCS_AREA_NAMESPACE, "tableCell") => format!("Cells.{index}."),
                    (DCS_AREA_NAMESPACE, "item") if parent == "tableCell" => {
                        format!("Item.{index}.")
                    }
                    (DCS_CORE_NAMESPACE, "item") if parent == "item" => {
                        format!("NestedParameterValues.{index}.")
                    }
                    (DCS_CORE_NAMESPACE | DCS_AREA_NAMESPACE, "item") => format!("Items.{index}."),
                    _ => {
                        let property = match (ns, tag) {
                            (DCS_NAMESPACE, "title") | (DCS_SETTINGS_NAMESPACE, "lwsTitle") => {
                                "Title."
                            }
                            (DCS_NAMESPACE | DCS_SETTINGS_NAMESPACE, "presentation") => {
                                "Presentation."
                            }
                            (DCS_SETTINGS_NAMESPACE, "userSettingPresentation") => {
                                "UserSettingPresentation."
                            }
                            (DCS_SETTINGS_NAMESPACE, "lwsPresentationValue") => {
                                "PresentationValue."
                            }
                            (DCS_CORE_NAMESPACE | DCS_AREA_NAMESPACE, "value")
                                if child.scope.has_type(
                                    child.element,
                                    DESIGNER_DATA_CORE,
                                    "LocalStringType",
                                ) =>
                            {
                                // Only the named format parameters use the project's
                                // script variant. Other localized values are captions.
                                if let Some(parameter) = node.child(ns, "parameter") {
                                    child.is_format = matches!(
                                        leaf_text(parameter.element)?.as_str(),
                                        "Format" | "EditFormat"
                                    );
                                }
                                ""
                            }
                            _ => continue,
                        };
                        if child.child(DESIGNER_DATA_CORE, "item").is_some() {
                            fields.push((format!("{key}{property}Content"), child));
                        }
                        continue;
                    }
                };
                pending.push((format!("{key}{suffix}"), child));
            }
        }
    }
    Ok(fields)
}

fn settings_item_key(item: &TemplateElement<'_>, index: usize) -> Result<String, String> {
    for (kind, prefix) in [
        ("StructureItemGroup", "Group"),
        ("StructureItemTable", "Table"),
        ("StructureItemChart", "Chart"),
        ("StructureItemNestedObject", "DCSSettings"),
    ] {
        if item
            .scope
            .has_type(item.element, DCS_SETTINGS_NAMESPACE, kind)
        {
            if let Some(name) = item
                .child(DCS_SETTINGS_NAMESPACE, "name")
                .map(|name| leaf_text(name.element))
                .transpose()?
                .filter(|s| !s.is_empty())
            {
                return Ok(format!("{prefix}.{name}."));
            }
            return Ok(format!("Items.{index}.{prefix}."));
        }
    }
    Ok(format!("Items.{index}."))
}

fn named_key(
    node: &TemplateElement<'_>,
    namespace: &'static str,
    name_tag: &str,
    prefix: &str,
) -> Result<String, String> {
    let name = node
        .child(namespace, name_tag)
        .ok_or_else(|| format!("localized property has no {name_tag}"))?;
    Ok(format!("{prefix}.{}.", leaf_text(name.element)?))
}

fn composition_dataset_fields<'a>(
    dataset: TemplateElement<'a>,
    key: String,
    fields: &mut Vec<(String, TemplateElement<'a>)>,
) -> Result<(), TemplateProblem> {
    let mut pending = vec![(dataset, key)];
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
            let field_key = named_key(&field, DCS_NAMESPACE, identifier, kind)?;
            fields.push((format!("{dataset_key}.{field_key}"), field));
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
