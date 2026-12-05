//! Restore the descriptors and separately stored bodies of adopted child forms.
use crate::{
    EdtError,
    borrowed_children::{adopted_properties, field, parse_binding},
    borrowed_descriptors::attach_states,
    borrowed_form,
    borrowed_form_calls::Calls,
    borrowed_languages::{
        attribute, child, leaf_text, remove_child, replace_child, require_unqualified_element,
        required_text, serialize, value,
    },
    bounded,
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
use morph1c_core::{
    ir::{FormBody, MetadataObject, ObjectKind, Uuid},
    version::{FormatVersion, with_source_version},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

#[derive(Default)]
pub(crate) struct Forms {
    forms: BTreeMap<String, AdoptedForm>,
    pub(crate) staged_bodies: BTreeMap<String, Vec<u8>>,
    pub(crate) consumed: BTreeSet<String>,
}

struct AdoptedForm {
    name: String,
    own: ObjectUuid,
    base: ObjectUuid,
    body: Option<Calls>,
    inherited: Option<FormBody>,
    module_only: Option<Vec<u8>>,
}

impl Forms {
    pub(crate) fn prepare(
        root: &XmlElement,
        owner: &str,
        source: &Path,
        inventory: &BTreeSet<&str>,
        version: FormatVersion,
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
            if element.name().raw() != "forms" {
                nodes.push(node.clone());
                continue;
            }
            if child(element, "objectBelonging")?.is_none()
                && child(element, "extension")?.is_none()
                && attribute(element, "extendedConfigurationObject").is_none()
            {
                nodes.push(XmlNode::Element(stage_owned_form_purposes(
                    element, owner, inventory,
                )?));
                continue;
            }
            require_unqualified_element(&[root], element)?;
            let name = required_text(element, "name")?;
            bounded::component(&name)?;
            if name.trim().is_empty() || name.trim() != name {
                return Err(EdtError::new("invalid adopted form name"));
            }
            let (own, base, controls) = parse_binding(&[root], element, "BasicFormExtension")?;
            if !identities.insert(own) || !bases.insert(base) {
                return Err(EdtError::new("duplicate adopted form identity"));
            }
            let mut extended_form = false;
            for entry in controls.children() {
                let Some(flag) = field(entry)? else { continue };
                require_unqualified_element(&[root, element, controls], flag)?;
                match flag.name().raw() {
                    "extendedConfigurationObject" => {}
                    "form" if !extended_form && leaf_text(flag)? == "Extended" => {
                        extended_form = true
                    }
                    name => {
                        return Err(EdtError::new(format!(
                            "unsupported adopted form control {name}"
                        )));
                    }
                }
            }
            for entry in element.children() {
                let Some(p) = field(entry)? else { continue };
                require_unqualified_element(&[root, element], p)?;
                if !matches!(
                    p.name().raw(),
                    "name" | "comment" | "objectBelonging" | "extension"
                ) {
                    return Err(EdtError::new(
                        "unsupported adopted form descriptor property",
                    ));
                }
            }
            let form = format!("{owner}/Forms/{name}");
            let current = format!("{form}/Form.form");
            let sidecar = format!("{form}/Module.bsl");
            let base_prefix = format!("{form}/BaseForm/");
            let base_items: Vec<_> = inventory
                .iter()
                .filter_map(|path| path.strip_prefix(&base_prefix))
                .collect();
            let base_exists = base_items.contains(&"Form.form");

            let (body, module_only) = if inventory.contains(current.as_str()) && extended_form {
                let raw = fs::read(source.join(&current)).map_err(EdtError::source)?;
                let (bytes, modes) = Calls::prepare(&raw)
                    .map_err(|error| EdtError::new(format!("{current}: {error}")))?;
                result.staged_bodies.insert(current, bytes);
                (Some(modes), None)
            } else if !inventory.contains(current.as_str())
                && inventory.contains(sidecar.as_str())
                && base_items.is_empty()
            {
                let module = fs::read(source.join(&sidecar)).map_err(EdtError::source)?;
                std::str::from_utf8(&module).map_err(EdtError::source)?;
                result.consumed.insert(sidecar);
                (None, Some(module))
            } else {
                return Err(EdtError::new(format!(
                    "{form}: adopted form has inconsistent body files"
                )));
            };
            if !base_items.is_empty() && (!base_exists || body.is_none()) {
                return Err(EdtError::new(
                    "adopted BaseForm assets lack their form descriptor",
                ));
            }
            let inherited = if base_exists {
                let inherited =
                    read_base(source, &form, &base_prefix, &base_items, own, version)
                        .map_err(|error| EdtError::new(format!("{base_prefix}: {error}")))?;
                result
                    .consumed
                    .extend(base_items.iter().map(|item| format!("{base_prefix}{item}")));
                Some(inherited)
            } else {
                None
            };
            let staged = remove_child(&remove_child(element, "extension"), "objectBelonging");
            let attrs = staged
                .attributes()
                .iter()
                .filter(|attr| {
                    !matches!(attr.kind(),
                AttributeKind::Ordinary(name) if name.raw()=="extendedConfigurationObject")
                })
                .cloned()
                .collect();
            let mut form_props = staged.children().to_vec();
            form_props.push(XmlNode::Element(value("usePurposes", "PersonalComputer")?));
            nodes.push(XmlNode::Element(XmlElement::with_parts(
                staged.name().clone(),
                attrs,
                form_props,
            )));

            if result
                .forms
                .insert(
                    name.clone(),
                    AdoptedForm {
                        name,
                        own,
                        base,
                        body,
                        inherited,
                        module_only,
                    },
                )
                .is_some()
            {
                return Err(EdtError::new("duplicate adopted form name"));
            }
        }
        Ok((root.with_children(nodes), result))
    }

    pub(crate) fn write_designer(
        &self,
        owner_path: &Path,
        version: FormatVersion,
    ) -> Result<(), EdtError> {
        for item in self.forms.values() {
            let path = owner_path.join("Forms").join(format!("{}.xml", item.name));
            item.write_descriptor(&path)?;
            let form = owner_path.join("Forms").join(&item.name).join("Ext");
            if let Some(calls) = &item.body {
                borrowed_form::attach_nested(
                    &form.join("Form.xml"),
                    item.inherited.as_ref(),
                    item.own,
                    version,
                    calls,
                )?;
            } else if let Some(module) = &item.module_only {
                let parent = form.join("Form");
                fs::create_dir_all(&parent).map_err(EdtError::source)?;
                let path = parent.join("Module.bsl");
                if path.exists() || form.join("Form.xml").exists() {
                    return Err(EdtError::new(
                        "generated module-only form unexpectedly has a body",
                    ));
                }
                let mut bytes = Vec::new();
                if !module.starts_with(b"\xef\xbb\xbf") {
                    bytes.extend_from_slice(b"\xef\xbb\xbf");
                }
                bytes.extend_from_slice(module);
                fs::write(path, bytes).map_err(EdtError::source)?;
            }
        }
        Ok(())
    }
}

/// A new managed form under a borrowed owner can omit its applicability in
/// EDT. The native descriptor supplies both purposes in this case.
fn stage_owned_form_purposes(
    element: &XmlElement,
    owner: &str,
    inventory: &BTreeSet<&str>,
) -> Result<XmlElement, EdtError> {
    if element.children().iter().any(
        |node| matches!(node, XmlNode::Element(member) if member.name().raw() == "usePurposes"),
    ) {
        return Ok(element.clone());
    }
    let name = required_text(element, "name")?;
    bounded::component(&name)?;
    if !inventory.contains(format!("{owner}/Forms/{name}/Form.form").as_str()) {
        return Ok(element.clone());
    }
    let mut children = element.children().to_vec();
    for purpose in ["PersonalComputer", "MobileDevice"] {
        children.push(XmlNode::Element(value("usePurposes", purpose)?));
    }
    Ok(element.with_children(children))
}

impl AdoptedForm {
    fn write_descriptor(&self, path: &Path) -> Result<(), EdtError> {
        let bytes = fs::read(path).map_err(EdtError::source)?;
        let doc = XmlReader::from_slice(&bytes).map_err(EdtError::source)?;
        let root = doc.root();
        let descriptor = child(root, "Form")?
            .ok_or_else(|| EdtError::new("generated form descriptor is missing"))?;
        let properties = child(descriptor, "Properties")?
            .ok_or_else(|| EdtError::new("generated form properties are missing"))?;
        let uid = attribute(descriptor, "uuid").and_then(|uid| ObjectUuid::parse(uid).ok());
        if uid != Some(self.own)
            || required_text(properties, "Name")? != self.name
            || required_text(properties, "FormType")? != "Managed"
        {
            return Err(EdtError::new(
                "generated adopted form descriptor differs from its source",
            ));
        }
        let properties = adopted_properties(properties, self.base, &["FormType"])?;
        let descriptor = replace_child(descriptor, properties);
        let descriptor = attach_states(root, descriptor, &[("Form", "Extended")])?;
        let out = serialize(&doc.with_root(replace_child(root, descriptor)))?;
        fs::write(path, out).map_err(EdtError::source)
    }
}

fn read_base(
    root: &Path,
    form: &str,
    prefix: &str,
    assets: &[&str],
    own: ObjectUuid,
    version: FormatVersion,
) -> Result<FormBody, EdtError> {
    // Reuse the ordinary form-sidecar decoder on an isolated anchor. BaseForm
    // carries the same EDT sidecars as its enclosing form.
    let temp = tempfile::Builder::new()
        .prefix("ibcmd-base-form-")
        .tempdir()
        .map_err(EdtError::source)?;
    for relative in assets {
        let dest = temp.path().join(relative);
        let src = root.join(format!("{prefix}{relative}"));
        fs::create_dir_all(
            dest.parent()
                .ok_or_else(|| EdtError::new("invalid adopted BaseForm asset path"))?,
        )
        .map_err(EdtError::source)?;
        if *relative == "Form.form" {
            let bytes = fs::read(&src).map_err(EdtError::source)?;
            let bytes = Calls::prepare_base(&bytes)?;
            fs::write(dest, bytes).map_err(EdtError::source)?;
        } else if valid_companion(relative) {
            let bytes = fs::read(&src).map_err(EdtError::source)?;
            if fs::read(root.join(form).join(relative)).map_err(EdtError::source)? != bytes {
                return Err(EdtError::new(
                    "adopted BaseForm companion differs from the current form",
                ));
            }
            fs::write(dest, bytes).map_err(EdtError::source)?;
        } else {
            return Err(EdtError::new(format!(
                "unsupported adopted BaseForm companion {relative}"
            )));
        }
    }
    let mut form = MetadataObject::new(
        ObjectKind::new("CommonForm"),
        "Snapshot",
        Uuid(*own.as_bytes()),
    );
    with_source_version(Some(version), || {
        morph1c_pipeline::attach_form_body(
            morph1c_pipeline::Format::Edt,
            "CommonForm",
            &temp.path().join("Snapshot.mdo"),
            &mut form,
        )
    })
    .map_err(EdtError::source)?;
    form.form_bodies
        .pop()
        .map(|body| body.body)
        .ok_or_else(|| EdtError::new("adopted BaseForm did not produce a typed snapshot"))
}

fn valid_companion(relative: &str) -> bool {
    let parts: Vec<_> = relative.split('/').collect();
    match parts.as_slice() {
        ["ConditionalAppearance.dcssca"] => true,
        ["Items", name, "Picture.png"] | ["Attributes", name, "ExtInfo", "ListSettings.dcss"] => {
            !name.is_empty() && bounded::component(name).is_ok()
        }
        _ => false,
    }
}

#[cfg(test)]
mod owned_purpose_tests {
    use super::*;

    #[test]
    fn defaults_only_missing_purposes_on_an_owned_managed_form() -> Result<(), EdtError> {
        let owner = "Catalogs/Probe";
        let files = BTreeSet::from(["Catalogs/Probe/Forms/Choice/Form.form"]);
        for (xml, inventory, expected) in [
            (
                "<forms><name>Choice</name></forms>",
                files.clone(),
                vec!["PersonalComputer", "MobileDevice"],
            ),
            (
                "<forms><name>Choice</name><usePurposes>PersonalComputer</usePurposes></forms>",
                files,
                vec!["PersonalComputer"],
            ),
            (
                "<forms><name>Choice</name></forms>",
                BTreeSet::new(),
                vec![],
            ),
        ] {
            let doc = XmlReader::from_slice(xml.as_bytes()).map_err(EdtError::source)?;
            let staged = stage_owned_form_purposes(doc.root(), owner, &inventory)?;
            let purposes = staged
                .children()
                .iter()
                .filter_map(|node| match node {
                    XmlNode::Element(element) if element.name().raw() == "usePurposes" => {
                        Some(leaf_text(element))
                    }
                    _ => None,
                })
                .collect::<Result<Vec<_>, _>>()?;
            assert_eq!(purposes, expected);
        }
        Ok(())
    }
}
