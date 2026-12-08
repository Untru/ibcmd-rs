//! A CFE form can inherit pictures without storing their values in its layout.

use std::collections::BTreeSet;

use super::adopted_form_commands::{Control, controls, form, matching_control, rewrite, snapshot};
use super::adopted_form_data_paths::{
    attributes, data_path, field, has_native_type_prefixes, is_dynamic_list,
};
use super::adopted_form_layout::matching_main_form_item;
use super::{attr, elements, scalar};
use crate::{AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter};

const PICTURE_PATH: &str = "RowPictureDataPath";
const READABLE_NS: &str = "http://v8.1c.ru/8.3/xcf/readable";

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

/// EDT omits standard and common picture references on borrowed decorations.
/// Project only the unchanged main-form value so an authored override survives.
pub fn project_inherited_form_picture_decorations(
    expected: &[u8],
    inherited: &[u8],
) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let inherited = XmlReader::from_slice(inherited).ok()?;
    let (own, main) = (expected.root(), inherited.root());
    if !form(own) || !form(main) || !has_readable_prefix(own) || !has_readable_prefix(main) {
        return None;
    }
    let base = snapshot(own)??;
    if attr(base, "version") != Some("2.20") {
        return None;
    }
    let own_controls = controls(own)?;
    let base_controls = controls(base)?;
    let main_controls = controls(main)?;
    let mut removals = BTreeSet::new();
    for live in &own_controls {
        let &(kind, id, _) = live.path.last()?;
        if kind != "PictureDecoration"
            || !(1..1_000_000).contains(&id)
            || matching_control(&own_controls, live).is_none()
        {
            continue;
        }
        let Some(parent) = matching_main_form_item(&main_controls, live) else {
            continue;
        };
        let Some(main_picture) = decoration_picture(parent.node) else {
            continue;
        };
        let Some(saved) = matching_control(&base_controls, live)
            .or_else(|| renumbered_decoration(&base_controls, live, parent))
        else {
            continue;
        };
        let pictures = [saved.node, live.node].map(|node| (node, decoration_picture(node)));
        if pictures.iter().any(|&(node, picture)| {
            picture != Some(main_picture) && !matches!(field(node, "Picture"), Some(None))
        }) {
            continue;
        }
        removals.extend(
            pictures
                .into_iter()
                .filter_map(|(node, picture)| picture.map(|_| std::ptr::from_ref(node))),
        );
    }
    if removals.is_empty() {
        return None;
    }
    let root = rewrite(own, &|node, children| {
        if removals.contains(&(node as *const XmlElement)) {
            children.retain(|child| {
                !matches!(child, XmlNode::Element(element) if element.name().raw() == "Picture")
            });
        }
    });
    XmlWriter::to_vec(&expected.with_root(root), LexicalPolicy::Preserve).ok()
}

fn renumbered_decoration<'scope, 'xml>(
    saved_controls: &'scope [Control<'xml>],
    live: &Control<'_>,
    main: &Control<'_>,
) -> Option<&'scope Control<'xml>> {
    let &(_, _, name) = live.path.last()?;
    let mut matches = saved_controls
        .iter()
        .filter(|saved| saved.path.last().is_some_and(|&(_, _, item)| item == name));
    let saved = matches.next()?;
    if matches.next().is_some()
        || matching_control(saved_controls, saved).is_none()
        || saved.path.len() != live.path.len()
        || !saved.path.iter().zip(&live.path).all(
            |(&(saved_kind, saved_id, saved_name), &(live_kind, _, live_name))| {
                (1..1_000_000).contains(&saved_id)
                    && saved_kind == live_kind
                    && saved_name == live_name
            },
        )
    {
        return None;
    }
    let picture = decoration_picture(live.node)?;
    (decoration_picture(saved.node) == Some(picture)
        && decoration_picture(main.node) == Some(picture))
    .then_some(saved)
}

fn has_readable_prefix(root: &XmlElement) -> bool {
    let declares_xr = |attribute: &crate::Attribute| matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if name == "xr");
    if !root
        .attributes()
        .iter()
        .any(|attribute| declares_xr(attribute) && attribute.value() == READABLE_NS)
    {
        return false;
    }
    let mut pending: Vec<_> = elements(root).collect();
    while let Some(node) = pending.pop() {
        if node.attributes().iter().any(declares_xr) {
            return false;
        }
        pending.extend(elements(node));
    }
    true
}

fn decoration_picture(node: &XmlElement) -> Option<(&str, bool)> {
    let picture = field(node, "Picture")??;
    if !picture.attributes().is_empty()
        || picture.children().iter().any(|child| {
            !matches!(child, XmlNode::Element(_))
                && !matches!(child, XmlNode::Text(text) if text.value().trim().is_empty())
        })
    {
        return None;
    }
    let children: Vec<_> = elements(picture).collect();
    let [reference, transparent] = children.as_slice() else {
        return None;
    };
    if reference.name().raw() != "xr:Ref"
        || transparent.name().raw() != "xr:LoadTransparent"
        || !reference.attributes().is_empty()
        || !transparent.attributes().is_empty()
    {
        return None;
    }
    let reference = scalar(picture, "xr:Ref")?;
    let name = reference
        .strip_prefix("CommonPicture.")
        .or_else(|| reference.strip_prefix("StdPicture."))?;
    if name.is_empty() || !name.chars().all(|ch| ch == '_' || ch.is_alphanumeric()) {
        return None;
    }
    let transparent = match scalar(picture, "xr:LoadTransparent")? {
        "false" => false,
        "true" => true,
        _ => return None,
    };
    Some((reference, transparent))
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

    #[test]
    fn borrowed_picture_decoration_omits_only_recognized_references() {
        let project = super::project_inherited_form_picture_decorations;
        let wrap = |body| {
            format!(
                "<Form xmlns='http://v8.1c.ru/8.3/xcf/logform' xmlns:xr='http://v8.1c.ru/8.3/xcf/readable' version='2.20'>{body}</Form>"
            )
        };
        let control = |picture| {
            format!(
                "<ChildItems><PictureDecoration id='1' name='Guide'><Visible>true</Visible>{picture}</PictureDecoration></ChildItems>"
            )
        };
        let picture = "<Picture><xr:Ref>CommonPicture.Guide</xr:Ref><xr:LoadTransparent>false</xr:LoadTransparent></Picture>";
        let parent = wrap(control(picture));
        let own = wrap(format!(
            "{}<BaseForm version='2.20'>{}</BaseForm>",
            control(picture),
            control(picture)
        ));
        let output = project(own.as_bytes(), parent.as_bytes()).unwrap();
        assert!(crate::equal_ignoring_source_formatting(
            &output,
            own.replace(picture, "").as_bytes()
        ));
        let standard = own.replace("CommonPicture.Guide", "StdPicture.Question");
        let standard_parent = parent.replace("CommonPicture.Guide", "StdPicture.Question");
        assert!(project(standard.as_bytes(), standard_parent.as_bytes()).is_some());
        let snapshot_without_picture = own.replacen(
            &format!("<BaseForm version='2.20'>{}", control(picture)),
            &format!("<BaseForm version='2.20'>{}", control("")),
            1,
        );
        let changed_reference = picture.replace("CommonPicture.Guide", "StdPicture.Information");
        let renumbered = own.replacen(
            "<BaseForm version='2.20'><ChildItems><PictureDecoration id='1'",
            "<BaseForm version='2.20'><ChildItems><PictureDecoration id='12'",
            1,
        );
        for candidate in [&snapshot_without_picture, &renumbered] {
            let output = project(candidate.as_bytes(), parent.as_bytes()).unwrap();
            let clean = candidate.replace(picture, "");
            assert!(crate::equal_ignoring_source_formatting(
                &output,
                clean.as_bytes()
            ));
        }
        let panel = |name, body: &str| {
            format!("<ChildItems><UsualGroup id='4' name='{name}'>{body}</UsualGroup></ChildItems>")
        };
        let moved = panel("ExtensionPanel", &control(picture));
        let original_panel = wrap(panel("MainPanel", &control(picture)));
        let adopted = wrap(format!(
            "{moved}<BaseForm version='2.20'>{moved}</BaseForm>"
        ));
        let projected = project(adopted.as_bytes(), original_panel.as_bytes()).unwrap();
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            adopted.replace(picture, "").as_bytes()
        ));
        for changed in [
            own.replacen("id='1'", "id='2'", 1),
            own.replacen(picture, &changed_reference, 1),
            own.replacen("<xr:LoadTransparent>false", "<xr:LoadTransparent>true", 1),
            snapshot_without_picture.replacen(picture, &changed_reference, 1),
            own.replace(
                &format!("<BaseForm version='2.20'>{}", control(picture)),
                &format!("<BaseForm version='2.20'>{}", control(&changed_reference)),
            ),
            own.replacen("<BaseForm", "<BaseForm xmlns:xr='urn:wrong'", 1),
            own.replace("<Picture>", "<Picture flag='true'>"),
            renumbered.replacen(picture, &changed_reference, 1),
            own.replacen(
                "</Picture>",
                "<xr:LoadTransparent>false</xr:LoadTransparent></Picture>",
                1,
            ),
        ] {
            assert!(project(changed.as_bytes(), parent.as_bytes()).is_none());
        }
        assert!(
            project(
                renumbered.as_bytes(),
                parent
                    .replace("CommonPicture.Guide", "CommonPicture.Other")
                    .as_bytes()
            )
            .is_none()
        );
        let custom = own.replace("CommonPicture.Guide", "FormPicture.Guide");
        let custom_parent = parent.replace("CommonPicture.Guide", "FormPicture.Guide");
        assert!(project(custom.as_bytes(), custom_parent.as_bytes()).is_none());
        let own_range = own.replace("id='1'", "id='1000001'");
        let own_range_parent = parent.replace("id='1'", "id='1000001'");
        assert!(project(own_range.as_bytes(), own_range_parent.as_bytes()).is_none());
        let duplicate = own.replacen(
            "</ChildItems>",
            "<LabelDecoration id='2' name='Guide'/></ChildItems>",
            1,
        );
        assert!(project(duplicate.as_bytes(), parent.as_bytes()).is_none());
        let added = wrap(control(picture));
        assert!(project(added.as_bytes(), parent.as_bytes()).is_none());
    }
}
