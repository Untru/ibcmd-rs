//! Inherited dynamic-list maps are a property of the base form attribute.
//! EDT can repeat an unchanged path in the edited layout where a native
//! extension leaves the binding on the inherited form.

use std::collections::BTreeSet;

use super::adopted_form_commands::{Control, controls, form, matching_control, rewrite, snapshot};
use super::{attr, elements, namespace, scalar};
use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const DATA_PATH: &str = "DataPath";

fn declares_namespace(node: &XmlElement) -> bool {
    node.attributes()
        .iter()
        .any(|attribute| matches!(attribute.kind(), AttributeKind::Namespace(_)))
}

pub(super) fn has_native_type_prefixes(root: &XmlElement) -> bool {
    [
        ("v8", "http://v8.1c.ru/8.1/data/core"),
        ("cfg", "http://v8.1c.ru/8.1/data/enterprise/current-config"),
    ]
    .into_iter()
    .all(|(prefix, uri)| {
        root.attributes().iter().any(|attribute| {
            matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if name == prefix)
                && attribute.value() == uri
        })
    })
}

pub(super) fn field<'a>(node: &'a XmlElement, name: &str) -> Option<Option<&'a XmlElement>> {
    let mut candidates = elements(node).filter(|child| child.name().local() == name);
    let Some(element) = candidates.next() else {
        return Some(None);
    };
    (candidates.next().is_none() && element.name().raw() == name && namespace(element).is_none())
        .then_some(Some(element))
}

pub(super) fn data_path(node: &XmlElement) -> Option<Option<&str>> {
    match field(node, DATA_PATH)? {
        Some(_) => scalar(node, DATA_PATH).map(Some),
        None => Some(None),
    }
}

pub(super) fn attributes(root: &XmlElement) -> Option<Vec<(&str, i64, &XmlElement)>> {
    let Some(collection) = field(root, "Attributes")? else {
        return Some(Vec::new());
    };
    if declares_namespace(collection) {
        return None;
    }
    // Form-scoped DCS settings are serialized alongside declarations.
    // They do not introduce a form attribute or consume an attribute ID.
    let appearance = field(collection, "ConditionalAppearance")?;
    if appearance.is_some_and(|node| !node.attributes().is_empty()) {
        return None;
    }
    let mut ids = BTreeSet::new();
    let mut names = BTreeSet::new();
    elements(collection)
        .filter(|node| !appearance.is_some_and(|appearance| std::ptr::eq(*node, appearance)))
        .map(|attribute| {
            let id = attr(attribute, "id")?.parse::<i64>().ok()?;
            let name = attr(attribute, "name").filter(|name| !name.is_empty())?;
            (attribute.name().raw() == "Attribute"
                && !declares_namespace(attribute)
                && ids.insert(id)
                && names.insert(name))
            .then_some((name, id, attribute))
        })
        .collect()
}

pub(super) fn is_dynamic_list(attribute: &XmlElement) -> bool {
    field(attribute, "Type").flatten().is_some_and(|types| {
        let mut contents = elements(types);
        !declares_namespace(types)
            && contents.next().is_some()
            && contents.next().is_none()
            && scalar(types, "v8:Type") == Some("cfg:DynamicList")
    })
}

fn named_table<'scope, 'xml>(
    controls: &'scope [Control<'xml>],
    name: &str,
) -> Option<&'scope Control<'xml>> {
    let found = controls.iter().find(|control| {
        control
            .path
            .last()
            .is_some_and(|&(kind, _, candidate)| kind == "Table" && candidate == name)
    })?;
    matching_control(controls, found)
}

fn path_list<'a>(
    path: &'a str,
    own: &[Control<'_>],
    base: &[Control<'_>],
    parent: &[Control<'a>],
) -> Option<&'a str> {
    if let Some(path) = path.strip_prefix("Items.") {
        let (table, member) = path.split_once(".CurrentData.")?;
        if member.is_empty() || member.contains('~') {
            return None;
        }
        let inherited = named_table(parent, table)?;
        let list = data_path(inherited.node)??;
        for scope in [own, base] {
            let table = matching_control(scope, inherited)?;
            if data_path(table.node)?.is_some_and(|path| path != list) {
                return None;
            }
        }
        Some(list)
    } else {
        let (list, member) = path.split_once('.')?;
        (!list.is_empty() && !member.is_empty() && !path.contains('~')).then_some(list)
    }
}

fn inherited_item<'scope, 'xml>(
    own: &Control<'_>,
    snapshot: &'scope [Control<'xml>],
) -> Option<&'scope Control<'xml>> {
    if let Some(item) = matching_control(snapshot, own) {
        return Some(item);
    }
    // A native form field can change presentation from image to input while
    // retaining the same inherited field binding and control identity.
    let mut path = own.path.clone();
    let (kind, _, _) = path.last_mut()?;
    if *kind != "InputField" {
        return None;
    }
    *kind = "PictureField";
    matching_control(
        snapshot,
        &Control {
            node: own.node,
            path,
        },
    )
}

/// Remove an EDT copy of an unchanged inherited list field binding. The
/// caller resolves the exact main form UUID before supplying its XML. A new
/// control, different field or local list declaration remains untouched.
pub fn project_inherited_form_dynamic_list_paths(
    expected: &[u8],
    inherited: &[u8],
) -> Option<Vec<u8>> {
    let own = XmlReader::from_slice(expected).ok()?;
    let parent = XmlReader::from_slice(inherited).ok()?;
    let parent = parent.root();
    if !form(own.root()) || !form(parent) || !has_native_type_prefixes(parent) {
        return None;
    }
    let snapshot = snapshot(own.root())??;
    let own_attributes = attributes(own.root())?;
    let base_attributes = attributes(snapshot)?;
    let parent_attributes = attributes(parent)?;
    let own_controls = controls(own.root())?;
    let base_controls = controls(snapshot)?;
    let parent_controls = controls(parent)?;
    let mut inherited_paths = BTreeSet::new();
    for control in &own_controls {
        if !matches!(
            control.node.name().raw(),
            "Button" | "PictureField" | "InputField"
        ) {
            continue;
        }
        let Some(Some(path)) = data_path(control.node) else {
            continue;
        };
        if matching_control(&own_controls, control).is_none() {
            continue;
        }
        let Some(base_item) = inherited_item(control, &base_controls) else {
            continue;
        };
        if data_path(base_item.node) != Some(None)
            || matching_control(&parent_controls, base_item).and_then(|item| data_path(item.node))
                != Some(Some(path))
        {
            continue;
        }
        let Some(list) = path_list(path, &own_controls, &base_controls, &parent_controls) else {
            continue;
        };
        let Some(&(_, id, _)) = parent_attributes
            .iter()
            .find(|&&(name, _, value)| name == list && is_dynamic_list(value))
        else {
            continue;
        };
        if id > 0
            && own_attributes
                .iter()
                .chain(&base_attributes)
                .all(|&(name, own_id, _)| name != list && own_id != id)
        {
            inherited_paths.insert(control.node as *const XmlElement);
        }
    }
    if inherited_paths.is_empty() {
        return None;
    }
    let root = rewrite(own.root(), &|node, children| {
        if inherited_paths.contains(&(node as *const XmlElement)) {
            children.retain(|child| {
                !matches!(child, XmlNode::Element(element) if element.name().raw() == DATA_PATH)
            });
        }
    });
    XmlWriter::to_vec(&own.with_root(root), LexicalPolicy::Preserve).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORM: &str = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" version="2.20">"#;
    const MAIN: &str = r#"
<ChildItems><Table name="Rows" id="3">
    <DataPath>Documents</DataPath>
    <ChildItems>
        <Button name="Open" id="4"><DataPath>Items.Rows.CurrentData.Ref</DataPath></Button>
        <PictureField name="Badge" id="5"><DataPath>Documents.HasAlerts</DataPath></PictureField>
        <PictureField name="Indicator" id="6"><DataPath>Documents.Status</DataPath></PictureField>
    </ChildItems>
</Table></ChildItems>
<Attributes><Attribute name="Documents" id="17"><Type><v8:Type>cfg:DynamicList</v8:Type></Type></Attribute></Attributes>
</Form>"#;
    const ADOPTED: &str = r#"
<ChildItems><Table name="Rows" id="3">
    <ChildItems>
        <Button name="Open" id="4"><DataPath>Items.Rows.CurrentData.Ref</DataPath></Button>
        <PictureField name="Badge" id="5"><DataPath>Documents.HasAlerts</DataPath></PictureField>
        <InputField name="Indicator" id="6"><DataPath>Documents.Status</DataPath></InputField>
        <Button name="New" id="8"><DataPath>Items.Rows.CurrentData.Ref</DataPath></Button>
    </ChildItems>
</Table></ChildItems>
<BaseForm><ChildItems><Table name="Rows" id="3">
    <ChildItems>
        <Button name="Open" id="4"/>
        <PictureField name="Badge" id="5"/>
        <PictureField name="Indicator" id="6"/>
    </ChildItems>
</Table></ChildItems></BaseForm>
</Form>"#;

    #[test]
    fn repeated_paths_use_the_inherited_binding_on_the_same_control() {
        let source = format!("{FORM}{ADOPTED}");
        let parent = format!("{FORM}{MAIN}");
        let projected = String::from_utf8(
            project_inherited_form_dynamic_list_paths(source.as_bytes(), parent.as_bytes())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(projected.matches("<DataPath>").count(), 1);
        assert!(projected.contains(r#"<Button name="New" id="8"><DataPath>"#));
        assert!(projected.contains(r#"<InputField name="Indicator" id="6"></InputField>"#));
    }

    #[test]
    fn a_locally_declared_list_or_different_path_keeps_its_binding() {
        let source = format!("{FORM}{ADOPTED}");
        let parent = format!("{FORM}{MAIN}");
        let own_declaration = source.replace(
            "<BaseForm>",
            "<Attributes><Attribute id=\"17\" name=\"OtherList\"/></Attributes><BaseForm>",
        );
        let ambiguous_snapshot = source.replace(
            r#"<PictureField name="Badge" id="5"/>"#,
            r#"<PictureField name="Badge" id="5"><DataPath>Documents.Other</DataPath></PictureField>"#,
        );
        let project = |expected: &str, inherited: &str| {
            project_inherited_form_dynamic_list_paths(expected.as_bytes(), inherited.as_bytes())
                .map(|result| String::from_utf8(result).unwrap())
        };
        assert!(project(&own_declaration, &parent).is_none());
        let changed = source.replace("Documents.HasAlerts", "Documents.LocalValue");
        assert!(
            project(&changed, &parent)
                .unwrap()
                .contains("Documents.LocalValue")
        );
        assert!(
            project(&ambiguous_snapshot, &parent)
                .unwrap()
                .contains("Documents.HasAlerts")
        );
        let unsupported = source.replace("InputField", "LabelField");
        assert!(
            project(&unsupported, &parent)
                .unwrap()
                .contains("Documents.Status")
        );
    }

    #[test]
    fn a_duplicate_ancestor_makes_an_otherwise_unique_control_unusable() {
        let wrap = |body: &str| {
            body.replace(
                "<ChildItems><Table",
                "<ChildItems><UsualGroup name=\"Container\" id=\"9\"><ChildItems><Table",
            )
            .replace(
                "</Table></ChildItems>",
                "</Table></ChildItems></UsualGroup></ChildItems>",
            )
        };
        let parent = format!("{FORM}{}", wrap(MAIN));
        let source = format!("{FORM}{}", wrap(ADOPTED));
        let duplicate = source.replacen(
            "</UsualGroup>",
            "</UsualGroup><UsualGroup name=\"Container\" id=\"9\"/>",
            1,
        );
        assert!(
            project_inherited_form_dynamic_list_paths(source.as_bytes(), parent.as_bytes())
                .is_some()
        );
        assert!(
            project_inherited_form_dynamic_list_paths(duplicate.as_bytes(), parent.as_bytes())
                .is_none()
        );
    }
}
