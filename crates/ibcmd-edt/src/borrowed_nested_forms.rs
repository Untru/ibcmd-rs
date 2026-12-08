//! Restore the descriptors and separately stored bodies of adopted child forms.
use crate::{
    EdtError,
    borrowed_children::{adopted_properties, field, parse_binding},
    borrowed_descriptors::attach_states,
    borrowed_form,
    borrowed_form_calls::Calls,
    borrowed_languages::{
        attribute, child, leaf_text, namespace, remove_child, replace_child,
        require_unqualified_element, required_text, serialize, value,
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
            if element.name().raw() != "forms"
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
            let has_body = inventory.contains(current.as_str());
            let has_module = inventory.contains(sidecar.as_str());
            let base_prefix = format!("{form}/BaseForm/");
            let base_items: Vec<_> = inventory
                .iter()
                .filter_map(|path| path.strip_prefix(&base_prefix))
                .collect();
            let base_exists = base_items.contains(&"Form.form");

            let (body, module_only) = if has_body && extended_form {
                let raw = fs::read(source.join(&current)).map_err(EdtError::source)?;
                let (bytes, modes) = Calls::prepare(&raw)
                    .map_err(|error| EdtError::new(format!("{current}: {error}")))?;
                result.staged_bodies.insert(current, bytes);
                (Some(modes), None)
            } else if !has_body && base_items.is_empty() && !extended_form {
                // The EDT exporter reaches a form module through the loaded Form model.
                if has_module {
                    result.consumed.insert(sidecar);
                }
                (None, None)
            } else if !has_body && has_module && base_items.is_empty() {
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
        base_forms: Option<&Path>,
    ) -> Result<(), EdtError> {
        for item in self.forms.values() {
            let path = owner_path.join("Forms").join(format!("{}.xml", item.name));
            item.write_descriptor(&path)?;
            let form = owner_path.join("Forms").join(&item.name).join("Ext");
            if let Some(calls) = &item.body {
                let form_xml = form.join("Form.xml");
                borrowed_form::attach_nested(
                    &form_xml,
                    item.inherited.as_ref(),
                    item.own,
                    version,
                    calls,
                )?;
                if version == FormatVersion::new(2, 20) {
                    if let Some(base_forms) = base_forms {
                        if item.inherited.is_some() {
                            omit_inherited_button_pngs(&form, base_forms, &item.name, item.base)?;
                        } else if !form.join("Form/Items").exists() {
                            project_borrowed_form_envelopes(&form_xml, base_forms, item)?;
                        }
                    }
                }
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

fn project_borrowed_form_envelopes(
    output: &Path,
    base_forms: &Path,
    item: &AdoptedForm,
) -> Result<(), EdtError> {
    use ibcmd_xml::source_defaults::project_adopted_form_without_snapshot_with_main;

    // A missing BaseForm resource leaves the EDT item envelopes unresolved.
    // Use the exact adopted form in the main project to identify its controls.
    let Some(main) = verified_main_form_path(base_forms, &item.name, item.base)? else {
        return Ok(());
    };
    let original = fs::read(output).map_err(EdtError::source)?;
    let main = fs::read(main).map_err(EdtError::source)?;
    if let Some(projected) = project_adopted_form_without_snapshot_with_main(&original, &main) {
        crate::disk::ordinary(output, false)?;
        fs::write(output, projected).map_err(EdtError::source)?;
    }
    Ok(())
}

fn verified_main_form_path(
    base_forms: &Path,
    name: &str,
    base_id: ObjectUuid,
) -> Result<Option<std::path::PathBuf>, EdtError> {
    let main_descriptor = base_forms.join(format!("{name}.xml"));
    let main_form = base_forms.join(name).join("Ext/Form.xml");
    if ![&main_descriptor, &main_form]
        .into_iter()
        .all(|path| is_ordinary_file(path))
    {
        return Ok(None);
    }
    let bytes = fs::read(&main_descriptor).map_err(EdtError::source)?;
    let descriptor = XmlReader::from_slice(&bytes).map_err(EdtError::source)?;
    let root = descriptor.root();
    let Some(form) = child(root, "Form")? else {
        return Ok(None);
    };
    let Some(properties) = child(form, "Properties")? else {
        return Ok(None);
    };
    if root.name().raw() != "MetaDataObject"
        || attribute(root, "version") != Some("2.20")
        || namespace(&[root, form, properties], None) != Some("http://v8.1c.ru/8.3/MDClasses")
        || attribute(form, "uuid").and_then(|id| ObjectUuid::parse(id).ok()) != Some(base_id)
        || required_text(properties, "Name")? != name
        || required_text(properties, "FormType")? != "Managed"
        || child(properties, "ExtendedConfigurationObject")?.is_some()
    {
        return Ok(None);
    }
    Ok(Some(main_form))
}

fn omit_inherited_button_pngs(
    output: &Path,
    base_forms: &Path,
    name: &str,
    base_id: ObjectUuid,
) -> Result<(), EdtError> {
    use ibcmd_xml::source_defaults::project_inherited_button_pngs;

    let output_form = output.join("Form.xml");
    if !is_ordinary_file(&output_form) {
        return Ok(());
    }
    let xml = fs::read(&output_form).map_err(EdtError::source)?;
    if !xml
        .windows(b">Picture.png<".len())
        .any(|text| text == b">Picture.png<")
    {
        return Ok(());
    }
    let Some(main_form) = verified_main_form_path(base_forms, name, base_id)? else {
        return Ok(());
    };
    let main = base_forms.join(name).join("Ext");
    let asset = |directory: &Path, button: &str| {
        directory
            .join("Form/Items")
            .join(button)
            .join("Picture.png")
    };
    let same_asset = |button: &str| {
        if bounded::component(button).is_err() {
            return false;
        }
        let staged = asset(output, button);
        let inherited = asset(&main, button);
        if !is_ordinary_file(&staged) || !is_ordinary_file(&inherited) {
            return false;
        }
        let (Ok(staged), Ok(inherited)) = (fs::read(staged), fs::read(inherited)) else {
            return false;
        };
        staged.starts_with(b"\x89PNG\r\n\x1a\n") && staged == inherited
    };
    let main_xml = fs::read(main_form).map_err(EdtError::source)?;
    if let Some((projected, pictures)) = project_inherited_button_pngs(&xml, &main_xml, same_asset)
    {
        crate::disk::ordinary(&output_form, false)?;
        fs::write(output_form, projected).map_err(EdtError::source)?;
        for picture in pictures {
            let path = asset(output, &picture);
            if !is_ordinary_file(&path) {
                return Err(EdtError::new(
                    "staged inherited button PNG changed during projection",
                ));
            }
            fs::remove_file(path).map_err(EdtError::source)?;
        }
    }
    Ok(())
}

fn is_ordinary_file(path: &Path) -> bool {
    crate::disk::ordinary(path, false).is_ok()
        && path
            .ancestors()
            .skip(1)
            .filter(|parent| !parent.as_os_str().is_empty())
            .all(|parent| crate::disk::ordinary(parent, true).is_ok())
}

#[cfg(test)]
#[test]
fn inherited_button_png_is_omitted_only_for_identical_assets_without_other_references()
-> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let base_forms = temp.path().join("base/Forms");
    let main = base_forms.join("Choice/Ext");
    let staged = temp.path().join("staged/Forms/Choice/Ext");
    let picture_path = "Form/Items/ProbeButton/Picture.png";
    for form in [&main, &staged] {
        fs::create_dir_all(form.join(picture_path).parent().unwrap())?;
    }
    let id = "b1000000-0000-4000-8000-000000000109";
    fs::write(
        base_forms.join("Choice.xml"),
        format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="2.20"><Form uuid="{id}"><Properties><Name>Choice</Name><FormType>Managed</FormType></Properties></Form></MetaDataObject>"#
        ),
    )?;
    let button = r#"<ChildItems><Button name="ProbeButton" id="1"><Picture><xr:Abs>Picture.png</xr:Abs><xr:LoadTransparent>false</xr:LoadTransparent></Picture></Button></ChildItems>"#;
    let document = |content: &str| {
        format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" version="2.20">{content}</Form>"#
        )
    };
    fs::write(main.join("Form.xml"), document(button))?;
    let base_id = ObjectUuid::parse(id)?;
    let shared = b"\x89PNG\r\n\x1a\ncomponent A";
    let different = b"\x89PNG\r\n\x1a\ncomponent B";
    for (main_bytes, other_reference, removed) in [
        (shared, "", true),
        (different, "", false),
        (
            shared,
            "<Picture><xr:Abs>Items/ProbeButton/Picture.png</xr:Abs></Picture>",
            false,
        ),
    ] {
        let source = document(&format!(
            "{button}<BaseForm version='2.20'>{button}</BaseForm>{other_reference}"
        ));
        fs::write(staged.join("Form.xml"), &source)?;
        fs::write(staged.join(picture_path), shared)?;
        fs::write(main.join(picture_path), main_bytes)?;
        omit_inherited_button_pngs(&staged, &base_forms, "Choice", base_id)?;
        let result = fs::read_to_string(staged.join("Form.xml"))?;
        assert_eq!(staged.join(picture_path).exists(), !removed);
        assert_eq!(fs::read(main.join(picture_path))?, main_bytes);
        if removed {
            assert!(!result.contains("<Picture>"));
        } else {
            assert_eq!(result, source);
            assert_eq!(fs::read(staged.join(picture_path))?, shared);
        }
    }
    Ok(())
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
