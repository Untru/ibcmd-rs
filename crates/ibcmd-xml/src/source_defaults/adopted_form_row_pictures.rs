//! A CFE table can inherit its row picture without storing the main field's id.

use std::collections::BTreeSet;

use super::adopted_form_commands::{controls, form, matching_control, rewrite, snapshot};
use super::adopted_form_data_paths::{
    attributes, data_path, field, has_native_type_prefixes, is_dynamic_list,
};
use super::scalar;
use crate::{LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const PICTURE_PATH: &str = "RowPictureDataPath";

/// Remove a copied main-form row picture from the detached BaseForm layout
/// only when the live and base tables both inherit the underlying list. Their
/// native picture slots are empty in this case.
pub fn project_inherited_form_row_pictures(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let inherited = XmlReader::from_slice(inherited).ok()?;
    let (own, main) = (expected.root(), inherited.root());
    if !form(own) || !form(main) || !has_native_type_prefixes(main) {
        return None;
    }
    let base = snapshot(own)??;
    let own_controls = controls(own)?;
    let base_controls = controls(base)?;
    let main_controls = controls(main)?;
    let own_attributes = attributes(own)?;
    let base_attributes = attributes(base)?;
    let main_attributes = attributes(main)?;
    let mut removals = BTreeSet::new();
    for saved in &base_controls {
        if saved.node.name().raw() != "Table" || matching_control(&base_controls, saved).is_none() {
            continue;
        }
        let Some(live) = matching_control(&own_controls, saved) else {
            continue;
        };
        let Some(parent) = matching_control(&main_controls, saved) else {
            continue;
        };
        if data_path(saved.node) != Some(None)
            || !matches!(field(live.node, PICTURE_PATH), Some(None))
            || !matches!(
                (
                    field(saved.node, PICTURE_PATH),
                    field(parent.node, PICTURE_PATH)
                ),
                (Some(Some(_)), Some(Some(_)))
            )
        {
            continue;
        }
        let Some(Some(list)) = data_path(parent.node) else {
            continue;
        };
        let Some(picture) = scalar(saved.node, PICTURE_PATH) else {
            continue;
        };
        let live_path = data_path(live.node);
        if !(live_path == Some(None) || live_path == Some(Some(list)))
            || scalar(parent.node, PICTURE_PATH) != Some(picture)
            || !picture.split_once('.').is_some_and(|(owner, field)| {
                owner == list
                    && !field.is_empty()
                    && field.trim() == field
                    && !field.contains(['.', '~'])
            })
        {
            continue;
        }
        let Some(&(_, id, owner)) = main_attributes.iter().find(|&&(name, _, _)| name == list)
        else {
            continue;
        };
        if id <= 0
            || !is_dynamic_list(owner)
            || own_attributes
                .iter()
                .chain(&base_attributes)
                .any(|&(name, own_id, _)| name == list || own_id == id)
        {
            continue;
        }
        removals.insert(saved.node as *const XmlElement);
    }
    if removals.is_empty() {
        return None;
    }
    let root = rewrite(own, &|node, children| {
        if removals.contains(&(node as *const XmlElement)) {
            children.retain(|child| {
                !matches!(child, XmlNode::Element(element)
                if element.name().raw() == PICTURE_PATH)
            });
        }
    });
    XmlWriter::to_vec(&expected.with_root(root), LexicalPolicy::Preserve).ok()
}

#[cfg(test)]
mod tests {
    use super::project_inherited_form_row_pictures as project;

    #[test]
    fn row_picture_omission_requires_the_unchanged_inherited_native_binding() {
        let wrap = |body| {
            format!(
                concat!(
                    "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' xmlns:v8='http://v8.1c.ru/8.1/data/core'",
                    " xmlns:cfg='http://v8.1c.ru/8.1/data/enterprise/current-config' version='2.20'>{}</Form>"
                ),
                body
            )
        };
        let attributes = "<Attributes><Attribute id='2' name='List'><Type><v8:Type>cfg:DynamicList</v8:Type></Type></Attribute></Attributes>";
        let controls = |properties: &str| {
            format!("<ChildItems><Table id='26' name='Sales'>{properties}</Table></ChildItems>")
        };
        let picture = "<RowPictureDataPath>List.CustomPicture</RowPictureDataPath>";
        let parent = wrap(format!(
            "{}{attributes}",
            controls(&format!("<DataPath>List</DataPath>{picture}"))
        ));
        let saved = wrap(format!(
            "{}<BaseForm version='2.20'>{}</BaseForm>",
            controls(""),
            controls(picture)
        ));
        let projected = project(saved.as_bytes(), parent.as_bytes()).unwrap();
        let clean = saved.replace(picture, "");
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            clean.as_bytes()
        ));
        let repeated = saved.replacen("name='Sales'>", "name='Sales'><DataPath>List</DataPath>", 1);
        let repeated_projected = project(repeated.as_bytes(), parent.as_bytes()).unwrap();
        assert!(crate::equal_ignoring_source_formatting(
            &repeated_projected,
            repeated.replace(picture, "").as_bytes()
        ));
        for changed in [
            saved.replace("List.CustomPicture", "List.OwnPicture"),
            saved.replacen(
                "name='Sales'>",
                "name='Sales'><DataPath>Other</DataPath>",
                1,
            ),
            saved.replacen("name='Sales'>", &format!("name='Sales'>{picture}"), 1),
            saved.replacen("id='26'", "id='27'", 1),
            saved.replacen("<BaseForm", &format!("{attributes}<BaseForm"), 1),
        ] {
            assert!(project(changed.as_bytes(), parent.as_bytes()).is_none());
        }
    }
}
