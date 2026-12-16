//! EDT adoption state on predefined catalog items.
use crate::{
    EdtError,
    borrowed_children::check_binding_class,
    borrowed_languages::{
        attribute, child, insert_before, leaf_text, remove_child, replace_child,
        require_unqualified_element, serialize, value,
    },
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{XmlElement, XmlNode, XmlReader};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default)]
pub(crate) struct Predefined(BTreeMap<ObjectUuid, &'static str>);

impl Predefined {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn prepare(
        owner: &XmlElement,
        extended: bool,
    ) -> Result<(XmlElement, Self), EdtError> {
        let mut states = Self::default();
        let Some(body) = child(owner, "predefined")? else {
            return Ok((owner.clone(), states));
        };
        if !extended {
            return Err(EdtError::new("predefined data lacks an Extended control"));
        }
        let body = map_items(body, "items", |item| {
            states.stage_item(&[owner, body], item)
        })?;
        Ok((replace_child(owner, body), states))
    }

    fn stage_item(
        &mut self,
        ancestors: &[&XmlElement],
        item: &XmlElement,
    ) -> Result<XmlElement, EdtError> {
        require_unqualified_element(ancestors, item)?;
        let mut scope = ancestors.to_vec();
        scope.push(item);
        let state = if let Some(control) = child(item, "extension")? {
            require_unqualified_element(&scope, control)?;
            let mut control_scope = scope.clone();
            control_scope.push(control);
            check_binding_class(&control_scope, control, "PredefinedItemExtension")?;
            let state = child(control, "state")?
                .ok_or_else(|| EdtError::new("predefined item extension lacks state"))?;
            require_unqualified_element(&control_scope, state)?;
            if control.children().iter().any(|node| match node {
                XmlNode::Element(element) => element.name() != state.name(),
                XmlNode::Text(text) => !text.value().trim().is_empty(),
                _ => true,
            }) {
                return Err(EdtError::new("unexpected predefined item control"));
            }
            match leaf_text(state)?.as_str() {
                "AdoptedCheck" => "AdoptedCheck",
                "Native" => "Native",
                _ => return Err(EdtError::new("unsupported predefined item state")),
            }
        } else {
            "Native"
        };
        if self.0.insert(item_id(item)?, state).is_some() {
            return Err(EdtError::new("duplicate predefined item ID"));
        }
        let staged = map_items(item, "content", |nested| self.stage_item(&scope, nested))?;
        Ok(remove_child(&staged, "extension"))
    }

    pub(crate) fn require_checked_items(&self) -> Result<(), EdtError> {
        if self.0.is_empty() || self.0.values().any(|state| *state != "AdoptedCheck") {
            return Err(EdtError::new(
                "checked predefined data requires adopted items",
            ));
        }
        Ok(())
    }

    pub(crate) fn write_designer(&self, owner: &Path) -> Result<(), EdtError> {
        if self.0.is_empty() {
            return Ok(());
        }
        let path = owner.join("Ext/Predefined.xml");
        let bytes = fs::read(&path).map_err(EdtError::source)?;
        let source = XmlReader::from_slice(&bytes).map_err(EdtError::source)?;
        let mut remaining = self.0.clone();
        let root = map_items(source.root(), "Item", |item| {
            restore_item(item, &mut remaining)
        })?;
        if !remaining.is_empty() {
            return Err(EdtError::new("generated predefined data is missing items"));
        }
        fs::write(path, serialize(&source.with_root(root))?).map_err(EdtError::source)
    }
}

fn item_id(item: &XmlElement) -> Result<ObjectUuid, EdtError> {
    let id = attribute(item, "id").ok_or_else(|| EdtError::new("predefined item is missing ID"))?;
    ObjectUuid::parse(id).map_err(EdtError::source)
}

fn map_items(
    parent: &XmlElement,
    tag: &str,
    mut convert: impl FnMut(&XmlElement) -> Result<XmlElement, EdtError>,
) -> Result<XmlElement, EdtError> {
    let mut nodes = parent.children().to_vec();
    for node in &mut nodes {
        if let XmlNode::Element(item) = node
            && item.name().raw() == tag
        {
            *item = convert(item)?;
        }
    }
    Ok(parent.with_children(nodes))
}

fn restore_item(
    item: &XmlElement,
    states: &mut BTreeMap<ObjectUuid, &'static str>,
) -> Result<XmlElement, EdtError> {
    let state = states
        .remove(&item_id(item)?)
        .ok_or_else(|| EdtError::new("unexpected item in generated predefined data"))?;
    let state = value("ExtensionState", state)?;
    if let Some(children) = child(item, "ChildItems")? {
        let children = map_items(children, "Item", |nested| restore_item(nested, states))?;
        return insert_before(&replace_child(item, children), "ChildItems", state);
    }
    // Add the final property with the same indentation as the existing fields.
    let mut nodes = item.children().to_vec();
    let index = match nodes.last() {
        Some(XmlNode::Text(text)) if text.value().trim().is_empty() => nodes.len() - 1,
        _ => nodes.len(),
    };
    if let Some(indent) = nodes
        .iter()
        .find(|node| matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()))
    {
        nodes.insert(index, indent.clone());
        nodes.insert(index + 1, XmlNode::Element(state));
    } else {
        nodes.insert(index, XmlNode::Element(state));
    }
    Ok(item.with_children(nodes))
}
