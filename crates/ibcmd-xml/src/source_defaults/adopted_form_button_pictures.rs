//! EDT omits a FormPicture on an inherited control during extension export.
use std::collections::BTreeSet;

use super::{
    adopted_form_commands::{controls, form, matching_control, rewrite, snapshot},
    attr, elements, scalar,
};
use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const READABLE_NS: &str = "http://v8.1c.ru/8.3/xcf/readable";
const PICTURE: &str = "Picture";
const FILE_NAME: &str = "Picture.png";

/// For an exact adopted form pair, remove only shared local button PNGs.
/// The caller compares the staged asset (already checked against the snapshot)
/// to the main asset before accepting the projection.
pub fn project_inherited_button_pngs(
    extension: &[u8],
    inherited: &[u8],
    mut identical_asset: impl FnMut(&str) -> bool,
) -> Option<(Vec<u8>, Vec<String>)> {
    let extension = XmlReader::from_slice(extension).ok()?;
    let main = XmlReader::from_slice(inherited).ok()?;
    if !form(extension.root()) || !form(main.root()) {
        return None;
    }
    let base = snapshot(extension.root())??;
    if attr(base, "version") != Some("2.20")
        || ![extension.root(), main.root()]
            .into_iter()
            .all(readable_namespace)
    {
        return None;
    }
    let own = controls(extension.root())?;
    let snapshot = controls(base)?;
    let main = controls(main.root())?;
    let mut buttons = BTreeSet::new();
    let mut assets = Vec::new();
    for control in &snapshot {
        let &(kind, _, name) = control.path.last()?;
        if kind != "Button" {
            continue;
        }
        let Some(base_picture) = png(control.node) else {
            continue;
        };
        let (Some(own_button), Some(main_button)) = (
            matching_control(&own, control),
            matching_control(&main, control),
        ) else {
            continue;
        };
        let Some(own_picture) = png(own_button.node) else {
            continue;
        };
        if matching_control(&snapshot, control).is_none()
            || png(main_button.node).is_none()
            || referenced_elsewhere(extension.root(), name, own_picture, base_picture)
            || !identical_asset(name)
        {
            continue;
        }
        buttons.extend([control.node as *const _, own_button.node as *const _]);
        assets.push(name.to_owned());
    }
    if assets.is_empty() {
        return None;
    }
    let root = rewrite(extension.root(), &|button, children| {
        if buttons.contains(&(button as *const _))
            && let Some(index) = children.iter().position(
                |node| matches!(node, XmlNode::Element(element) if element.name().raw() == PICTURE),
            )
        {
            children.remove(index);
            if index > 0
                && matches!(&children[index - 1], XmlNode::Text(text) if text.value().trim().is_empty())
            {
                children.remove(index - 1);
            }
        }
    });
    let bytes = XmlWriter::to_vec(&extension.with_root(root), LexicalPolicy::Preserve).ok()?;
    Some((bytes, assets))
}

fn png(button: &XmlElement) -> Option<&XmlElement> {
    let mut pictures = elements(button).filter(|node| node.name().local() == PICTURE);
    let picture = pictures.next()?;
    (pictures.next().is_none()
        && picture.name().raw() == PICTURE
        && picture.attributes().is_empty()
        && elements(picture).count() == 2
        && scalar(picture, "xr:Abs") == Some(FILE_NAME)
        && scalar(picture, "xr:LoadTransparent") == Some("false"))
    .then_some(picture)
}

fn referenced_elsewhere(
    root: &XmlElement,
    name: &str,
    active: &XmlElement,
    snapshot: &XmlElement,
) -> bool {
    let tail = format!("/{name}/{FILE_NAME}");
    let mut pending = vec![(root, None)];
    while let Some((node, item)) = pending.pop() {
        if std::ptr::eq(node, active) || std::ptr::eq(node, snapshot) {
            continue;
        }
        let item = attr(node, "name").or(item);
        let names_asset = |value: &str| {
            let value = value.trim().replace('\\', "/");
            (item.is_some_and(|item| item.eq_ignore_ascii_case(name))
                && value
                    .rsplit('/')
                    .next()
                    .is_some_and(|file| file.eq_ignore_ascii_case(FILE_NAME)))
                || value
                    .get(value.len().saturating_sub(tail.len())..)
                    .is_some_and(|end| end.eq_ignore_ascii_case(&tail))
        };
        if node
            .attributes()
            .iter()
            .any(|attribute| names_asset(attribute.value()))
        {
            return true;
        }
        for child in node.children() {
            match child {
                XmlNode::Element(child) => pending.push((child, item)),
                XmlNode::Text(text) if names_asset(text.value()) => return true,
                _ => {}
            }
        }
    }
    false
}

fn readable_namespace(root: &XmlElement) -> bool {
    if !root.attributes().iter().any(|attr| {
        matches!(attr.kind(), AttributeKind::Namespace(Some(prefix)) if prefix == "xr")
            && attr.value() == READABLE_NS
    }) {
        return false;
    }
    let mut pending: Vec<_> = elements(root).collect();
    while let Some(node) = pending.pop() {
        if declares_readable_prefix(node) {
            return false;
        }
        pending.extend(elements(node));
    }
    true
}

fn declares_readable_prefix(node: &XmlElement) -> bool {
    node.attributes()
        .iter()
        .any(|attr| matches!(attr.kind(), AttributeKind::Namespace(Some(prefix)) if prefix == "xr"))
}
