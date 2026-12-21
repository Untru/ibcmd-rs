//! Restore the descriptors of adopted child templates on compound owners.
use crate::{
    EdtError,
    borrowed_children::{adopted_properties, field, parse_optional_binding},
    borrowed_descriptors::attach_states,
    borrowed_languages::{
        attribute, child, leaf_text, remove_child, replace_child, require_unqualified_element,
        required_text, serialize, value,
    },
    bounded,
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default)]
pub(crate) struct Templates {
    templates: BTreeMap<String, AdoptedTemplate>,
}

struct AdoptedTemplate {
    name: String,
    own: ObjectUuid,
    base: Option<ObjectUuid>,
    extended_template: bool,
}

fn infer_template_type(file_name: &str) -> Option<&'static str> {
    Some(match file_name {
        "Template.mxlx" => "SpreadsheetDocument",
        "Template.dcs" => "DataCompositionSchema",
        "Template.txt" => "TextDocument",
        "Template.dcsat" => "DataCompositionAppearanceTemplate",
        "Template.html" => "HTMLDocument",
        "Template.bin" => "BinaryData",
        "Template.scheme" => "GraphicalSchema",
        "Template.geos" => "GeographicalSchema",
        _ => return None,
    })
}

impl Templates {
    pub(crate) fn prepare(
        root: &XmlElement,
        owner: &str,
        inventory: &BTreeSet<&str>,
        folders: &crate::child_folders::ChildFolders,
    ) -> Result<(XmlElement, Self), EdtError> {
        let mut result = Self::default();
        let mut nodes = Vec::with_capacity(root.children().len());
        let mut identities = BTreeSet::new();
        let mut bases = BTreeSet::new();
        for node in root.children() {
            let XmlNode::Element(element) = node else {
                nodes.push(node.clone());
                continue;
            };
            if element.name().raw() != "templates"
                || child(element, "objectBelonging")?.is_none()
                    && child(element, "extension")?.is_none()
                    && attribute(element, "extendedConfigurationObject").is_none()
            {
                nodes.push(node.clone());
                continue;
            }
            require_unqualified_element(&[root], element)?;
            let name = required_text(element, "name")?;
            bounded::component(&name)?;
            if name.trim().is_empty() || name.trim() != name {
                return Err(EdtError::new("invalid adopted template name"));
            }
            let (own, base, controls) =
                parse_optional_binding(&[root], element, "BasicTemplateExtension")?;
            if !identities.insert(own) || base.is_some_and(|base| !bases.insert(base)) {
                return Err(EdtError::new("duplicate adopted template identity"));
            }
            let mut extended_template = false;
            let mut checked_type = false;
            for entry in controls.children() {
                let Some(flag) = field(entry)? else { continue };
                require_unqualified_element(&[root, element, controls], flag)?;
                match flag.name().raw() {
                    "extendedConfigurationObject" => {}
                    "template" if !extended_template && leaf_text(flag)? == "Extended" => {
                        extended_template = true;
                    }
                    "templateType" if !checked_type && leaf_text(flag)? == "Checked" => {
                        checked_type = true;
                    }
                    other => {
                        return Err(EdtError::new(format!(
                            "unsupported adopted template control {other}"
                        )));
                    }
                }
            }
            let mut explicit_type = None;
            for entry in element.children() {
                let Some(prop) = field(entry)? else { continue };
                require_unqualified_element(&[root, element], prop)?;
                match prop.name().raw() {
                    "name" | "comment" | "objectBelonging" | "extension" => {}
                    "templateType" => {
                        explicit_type = Some(leaf_text(prop)?);
                    }
                    other => {
                        return Err(EdtError::new(format!(
                            "unsupported adopted template descriptor property {other}"
                        )));
                    }
                }
            }
            let template_folder = folders.original_folder(format!("{owner}/Templates/{name}"));
            let template_prefix = format!("{template_folder}/");
            let sidecars: Vec<_> = inventory
                .iter()
                .filter_map(|path| path.strip_prefix(&template_prefix))
                .collect();
            let inferred_type = if extended_template {
                if sidecars.is_empty() {
                    return Err(EdtError::new(format!(
                        "{owner}/Templates/{name}: adopted template is Extended without a body sidecar"
                    )));
                }
                if sidecars.len() != 1 || sidecars[0].contains('/') {
                    return Err(EdtError::new(format!(
                        "{owner}/Templates/{name}: unsupported adopted template sidecars"
                    )));
                }
                let kind = infer_template_type(sidecars[0]).ok_or_else(|| {
                    EdtError::new(format!(
                        "{owner}/Templates/{name}: unsupported adopted template sidecar {}",
                        sidecars[0]
                    ))
                })?;
                Some(kind)
            } else {
                if !sidecars.is_empty() {
                    return Err(EdtError::new(format!(
                        "{owner}/Templates/{name}: adopted template has body sidecars without an Extended control"
                    )));
                }
                None
            };
            let staged = remove_child(&remove_child(element, "extension"), "objectBelonging");
            let attrs = staged
                .attributes()
                .iter()
                .filter(|attr| {
                    !matches!(
                        attr.kind(),
                        AttributeKind::Ordinary(name) if name.raw() == "extendedConfigurationObject"
                    )
                })
                .cloned()
                .collect();
            let mut template_props = staged.children().to_vec();
            if explicit_type.is_none()
                && let Some(kind) = inferred_type
                && kind != "SpreadsheetDocument"
            {
                template_props.push(XmlNode::Element(value("templateType", kind)?));
            }
            nodes.push(XmlNode::Element(XmlElement::with_parts(
                staged.name().clone(),
                attrs,
                template_props,
            )));
            if result
                .templates
                .insert(
                    name.clone(),
                    AdoptedTemplate {
                        name,
                        own,
                        base,
                        extended_template,
                    },
                )
                .is_some()
            {
                return Err(EdtError::new("duplicate adopted template name"));
            }
        }
        Ok((root.with_children(nodes), result))
    }

    pub(crate) fn write_designer(&self, owner_path: &Path) -> Result<(), EdtError> {
        for item in self.templates.values() {
            let path = owner_path
                .join("Templates")
                .join(format!("{}.xml", item.name));
            item.write_descriptor(&path)?;
        }
        Ok(())
    }
}

impl AdoptedTemplate {
    fn write_descriptor(&self, path: &Path) -> Result<(), EdtError> {
        let bytes = fs::read(path).map_err(EdtError::source)?;
        let doc = XmlReader::from_slice(&bytes).map_err(EdtError::source)?;
        let root = doc.root();
        let descriptor = child(root, "Template")?
            .ok_or_else(|| EdtError::new("generated adopted template descriptor is missing"))?;
        let properties = child(descriptor, "Properties")?
            .ok_or_else(|| EdtError::new("generated adopted template lacks Properties"))?;
        let uid = attribute(descriptor, "uuid").and_then(|id| ObjectUuid::parse(id).ok());
        if uid != Some(self.own) || required_text(properties, "Name")? != self.name {
            return Err(EdtError::new(
                "generated adopted template identity differs from EDT",
            ));
        }
        let properties = adopted_properties(properties, self.base, &["TemplateType"])?;
        let descriptor = replace_child(descriptor, properties);
        let states: &[(&str, &str)] = if self.extended_template {
            &[("Template", "Extended")]
        } else {
            &[]
        };
        let descriptor = attach_states(root, descriptor, states)?;
        let out = serialize(&doc.with_root(replace_child(root, descriptor)))?;
        fs::write(path, out).map_err(EdtError::source)
    }
}
