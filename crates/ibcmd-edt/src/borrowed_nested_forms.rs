//! Restore the descriptors and separately stored bodies of adopted child forms.
use crate::{
    EdtError,
    borrowed_children::{adopted_properties, field, parse_binding, parse_optional_binding},
    borrowed_descriptors::attach_states,
    borrowed_form,
    borrowed_form_calls::Calls,
    borrowed_languages::{
        attribute, child, leaf_text, namespace, remove_child, replace_child,
        require_unqualified_element, required_text, serialize, value,
    },
    bounded,
};
use ibcmd_core::{identity::ObjectUuid, storage::Sha256Digest};
use ibcmd_xml::source_tree::SourceTree;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader, source_elements_equal};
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
    source_path: String,
    source_digest: Option<Sha256Digest>,
    own: ObjectUuid,
    base: Option<ObjectUuid>,
    extended_synonym: bool,
    body: Option<Calls>,
    inherited: Option<FormBody>,
    module_only: Option<Vec<u8>>,
}

/// A read-only proof for authorized target-locale changes during EDT conversion.
/// It verifies authored ownership and binds the resulting translated form bytes.
#[derive(Debug, Default)]
pub struct DetachedFormTranslationProof {
    forms: BTreeMap<String, TranslatedFormBinding>,
    languages: Vec<String>,
}

#[derive(Debug)]
struct TranslatedFormBinding {
    ids: (ObjectUuid, ObjectUuid),
    source_digest: Sha256Digest,
}

impl DetachedFormTranslationProof {
    pub fn from_authored_sources(
        extension: &SourceTree,
        main: &SourceTree,
        translated: &SourceTree,
        target_languages: &[String],
    ) -> Self {
        let main: BTreeMap<_, _> = main
            .entries()
            .iter()
            .map(|entry| (entry.path().as_str(), entry.bytes()))
            .collect();
        let extension: BTreeMap<_, _> = extension
            .entries()
            .iter()
            .map(|entry| (entry.path().as_str(), entry.bytes()))
            .collect();
        let mut forms = BTreeMap::new();
        for (path, active) in &extension {
            let Some(stem) = path.strip_suffix("/Form.form") else {
                continue;
            };
            let Some((owner, name)) = stem.rsplit_once("/Forms/") else {
                continue;
            };
            if !owner.starts_with("src/")
                || name.contains('/')
                || extension.contains_key(format!("{stem}/BaseForm/Form.form").as_str())
            {
                continue;
            }
            let Some(parent) = owner.rsplit('/').next() else {
                continue;
            };
            let owner_descriptor = format!("{owner}/{parent}.mdo");
            let Some(ids) = authored_form_binding(
                extension.get(owner_descriptor.as_str()).copied(),
                main.get(owner_descriptor.as_str()).copied(),
                name,
            ) else {
                continue;
            };
            if !main
                .get(path)
                .is_some_and(|base| authored_layout_is_shared(active, base))
            {
                continue;
            }
            let entries = translated.entries();
            let Ok(position) = entries.binary_search_by(|entry| entry.path().as_str().cmp(path))
            else {
                continue;
            };
            forms.insert(
                (*path).to_owned(),
                TranslatedFormBinding {
                    ids,
                    source_digest: entries[position].digest(),
                },
            );
        }
        let mut languages: Vec<_> = target_languages
            .iter()
            .map(|code| code.to_ascii_lowercase())
            .collect();
        languages.sort_unstable();
        languages.dedup();
        Self { forms, languages }
    }

    fn languages_for(&self, item: &AdoptedForm) -> &[String] {
        if self.forms.get(&item.source_path).is_some_and(|proof| {
            item.base.is_some_and(|base| proof.ids == (item.own, base))
                && item.source_digest == Some(proof.source_digest)
        }) {
            &self.languages
        } else {
            &[]
        }
    }
}

fn authored_form_binding(
    extension: Option<&[u8]>,
    main: Option<&[u8]>,
    name: &str,
) -> Option<(ObjectUuid, ObjectUuid)> {
    let extension = XmlReader::from_slice(extension?).ok()?;
    let main = XmlReader::from_slice(main?).ok()?;
    let (extension, main) = (extension.root(), main.root());
    let active = authored_form_descriptor(extension, name)?;
    let inherited = authored_form_descriptor(main, name)?;
    let (own, base, controls) = parse_binding(&[extension], active, "BasicFormExtension").ok()?;
    let main_id = ObjectUuid::parse(attribute(inherited, "uuid")?).ok()?;
    (main_id == base
        && required_text(controls, "form").ok().as_deref() == Some("Extended")
        && attribute(inherited, "extendedConfigurationObject").is_none()
        && child(inherited, "objectBelonging").ok()?.is_none())
    .then_some((own, base))
}

fn authored_form_descriptor<'a>(owner: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    let mut forms = owner.children().iter().filter_map(|node| match node {
        XmlNode::Element(form)
            if form.name().raw() == "forms"
                && required_text(form, "name").ok().as_deref() == Some(name) =>
        {
            Some(form)
        }
        _ => None,
    });
    let form = forms.next()?;
    forms.next().is_none().then_some(form)
}

fn authored_layout_is_shared(active: &[u8], main: &[u8]) -> bool {
    let (Ok(active), Ok(main)) = (XmlReader::from_slice(active), XmlReader::from_slice(main))
    else {
        return false;
    };
    let (active, main) = (active.root(), main.root());
    let is_form = |root: &XmlElement| {
        root.name().local() == "Form"
            && namespace(&[root], root.name().prefix()) == Some("http://g5.1c.ru/v8/dt/form")
    };
    if !is_form(active)
        || !is_form(main)
        || !active
            .attributes()
            .iter()
            .all(|attr| main.attributes().contains(attr))
    {
        return false;
    }
    let layout = |node: &XmlNode| match node {
        XmlNode::Element(node) => matches!(node.name().raw(), "items" | "autoCommandBar"),
        _ => false,
    };
    let mut inherited = main.children().iter().filter(|node| layout(node));
    active.children().iter().filter(|node| layout(node)).all(|node| {
        let XmlNode::Element(node) = node else { return false; };
        inherited.any(|candidate| matches!(candidate, XmlNode::Element(candidate) if authored_visual_features_are_shared(node, candidate)))
    })
}

fn authored_visual_features_are_shared(active: &XmlElement, main: &XmlElement) -> bool {
    if source_elements_equal(active, main) {
        return true;
    }
    if active.name() != main.name()
        || active.attributes().len() != main.attributes().len()
        || !active
            .attributes()
            .iter()
            .all(|attr| main.attributes().contains(attr))
        || !matches!(
            active.name().raw(),
            "items"
                | "autoCommandBar"
                | "extendedTooltip"
                | "contextMenu"
                | "extInfo"
                | "searchStringAddition"
                | "viewStatusAddition"
                | "searchControlAddition"
        )
    {
        return false;
    }
    let is_indentation =
        |node: &XmlNode| matches!(node, XmlNode::Text(text) if text.value().trim().is_empty());
    let mut inherited = main.children().iter().filter(|node| !is_indentation(node));
    active
        .children()
        .iter()
        .filter(|node| !is_indentation(node))
        .all(|node| {
            inherited.any(|candidate| match (node, candidate) {
                (XmlNode::Element(node), XmlNode::Element(candidate)) => {
                    authored_visual_features_are_shared(node, candidate)
                }
                _ => node == candidate,
            })
        })
}

impl Forms {
    pub(crate) fn prepare(
        root: &XmlElement,
        owner: &str,
        source: &Path,
        inventory: &BTreeSet<&str>,
        version: FormatVersion,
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
            let (own, base, controls) =
                parse_optional_binding(&[root], element, "BasicFormExtension")?;
            if !identities.insert(own) || base.is_some_and(|base| !bases.insert(base)) {
                return Err(EdtError::new("duplicate adopted form identity"));
            }
            let mut extended_form = false;
            let mut extended_synonym = false;
            for entry in controls.children() {
                let Some(flag) = field(entry)? else { continue };
                require_unqualified_element(&[root, element, controls], flag)?;
                match flag.name().raw() {
                    "extendedConfigurationObject" => {}
                    "form" if !extended_form && leaf_text(flag)? == "Extended" => {
                        extended_form = true
                    }
                    "synonym" if !extended_synonym && leaf_text(flag)? == "Extended" => {
                        extended_synonym = true
                    }
                    name => {
                        return Err(EdtError::new(format!(
                            "unsupported adopted form control {name}"
                        )));
                    }
                }
            }
            let mut found_synonym = false;
            for entry in element.children() {
                let Some(p) = field(entry)? else { continue };
                require_unqualified_element(&[root, element], p)?;
                match p.name().raw() {
                    "name" | "comment" | "objectBelonging" | "extension" => {}
                    "synonym" if extended_synonym => found_synonym = true,
                    _ => {
                        return Err(EdtError::new(
                            "unsupported adopted form descriptor property",
                        ));
                    }
                }
            }
            if extended_synonym && !found_synonym {
                return Err(EdtError::new("inconsistent adopted form synonym"));
            }
            let form = folders.original_folder(format!("{owner}/Forms/{name}"));
            let current = format!("{form}/Form.form");
            let source_path = format!("src/{current}");
            let sidecar = format!("{form}/Module.bsl");
            let has_body = inventory.contains(current.as_str());
            let has_module = inventory.contains(sidecar.as_str());
            let base_prefix = format!("{form}/BaseForm/");
            let base_items: Vec<_> = inventory
                .iter()
                .filter_map(|path| path.strip_prefix(&base_prefix))
                .collect();
            let base_exists = base_items.contains(&"Form.form");

            let (body, module_only, source_digest) = if has_body && extended_form {
                let raw = fs::read(source.join(&current)).map_err(EdtError::source)?;
                // These bytes are the actual EDT input, before preparing any call adapters.
                let digest = (!base_exists).then(|| Sha256Digest::for_bytes(&raw));
                let (bytes, modes) = Calls::prepare(&raw)
                    .map_err(|error| EdtError::new(format!("{current}: {error}")))?;
                result.staged_bodies.insert(current, bytes);
                (Some(modes), None, digest)
            } else if !has_body && base_items.is_empty() && !extended_form {
                // The EDT exporter reaches a form module through the loaded Form model.
                if has_module {
                    result.consumed.insert(sidecar);
                }
                (None, None, None)
            } else if !has_body && has_module && base_items.is_empty() {
                let module = fs::read(source.join(&sidecar)).map_err(EdtError::source)?;
                std::str::from_utf8(&module).map_err(EdtError::source)?;
                result.consumed.insert(sidecar);
                (None, Some(module), None)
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
                        source_path,
                        source_digest,
                        own,
                        base,
                        extended_synonym,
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
        translation_proof: Option<&DetachedFormTranslationProof>,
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
                if version == FormatVersion::new(2, 20)
                    && let Some(base_forms) = base_forms
                {
                    if item.inherited.is_some() {
                        if let Some(base) = item.base {
                            omit_inherited_button_pngs(&form, base_forms, &item.name, base)?;
                        }
                    } else if !form.join("Form/Items").exists() {
                        project_borrowed_form_envelopes(
                            &form_xml,
                            base_forms,
                            item,
                            translation_proof,
                        )?;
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
    translation_proof: Option<&DetachedFormTranslationProof>,
) -> Result<(), EdtError> {
    use ibcmd_xml::source_defaults::project_adopted_form_without_snapshot_with_translated_main;

    // A missing BaseForm resource leaves the EDT item envelopes unresolved.
    // Use the exact adopted form in the main project to identify its controls.
    let Some(base) = item.base else {
        return Ok(());
    };
    let Some(main) = verified_main_form_path(base_forms, &item.name, base)? else {
        return Ok(());
    };
    let original = fs::read(output).map_err(EdtError::source)?;
    let main = fs::read(main).map_err(EdtError::source)?;
    let languages = translation_proof.map_or(&[][..], |proof| proof.languages_for(item));
    if let Some(projected) =
        project_adopted_form_without_snapshot_with_translated_main(&original, &main, languages)
    {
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
fn detached_translation_proof_requires_matching_authored_layout_and_form_uuid() {
    use ibcmd_xml::source_tree::{SourceEntry, SourcePath};

    const DESCRIPTOR: &str = "src/InformationRegisters/Probe/Probe.mdo";
    const FORM: &str = "src/InformationRegisters/Probe/Forms/Choice/Form.form";
    const OWN: &str = "f1000000-0000-4000-8000-000000000001";
    const BASE: &str = "f1000000-0000-4000-8000-000000000002";
    let metadata = |form: &str| {
        format!(
            r#"<md:InformationRegister xmlns:md="http://g5.1c.ru/v8/dt/metadata/mdclass" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:ext="http://g5.1c.ru/v8/dt/metadata/mdclass/extension">{form}</md:InformationRegister>"#,
        )
    };
    let active_descriptor = metadata(&format!(
        r#"<forms uuid="{OWN}" extendedConfigurationObject="{BASE}"><name>Choice</name><objectBelonging>Adopted</objectBelonging><extension xsi:type="ext:BasicFormExtension"><extendedConfigurationObject>Checked</extendedConfigurationObject><form>Extended</form></extension></forms>"#,
    ));
    let main_descriptor = metadata(&format!(
        r#"<forms uuid="{BASE}"><name>Choice</name></forms>"#
    ));
    let active_form = r#"<f:Form xmlns:f="http://g5.1c.ru/v8/dt/form"><items><name>Organization</name><id>4</id><title><key>en</key><value>Organization</value></title><extInfo><visible>true</visible></extInfo></items></f:Form>"#;
    let main_form = active_form.replace(
        "<visible>true</visible>",
        "<handlers/><visible>true</visible>",
    );
    let tree = |descriptor: &str, form: &str| {
        SourceTree::new(vec![
            SourceEntry::from_bytes(
                SourcePath::new(DESCRIPTOR).unwrap(),
                descriptor.as_bytes().to_vec(),
            )
            .unwrap(),
            SourceEntry::from_bytes(SourcePath::new(FORM).unwrap(), form.as_bytes().to_vec())
                .unwrap(),
        ])
        .unwrap()
    };
    let languages = ["ro".to_owned()];
    let translated_form = active_form.replace(
        "</title>",
        "</title><title><key>ro</key><value>Organizație</value></title>",
    );
    let translated = tree(&active_descriptor, &translated_form);
    let matching = DetachedFormTranslationProof::from_authored_sources(
        &tree(&active_descriptor, active_form),
        &tree(&main_descriptor, &main_form),
        &translated,
        &languages,
    );
    let prepared = |source: &str| AdoptedForm {
        name: "Choice".into(),
        source_path: FORM.into(),
        source_digest: Some(Sha256Digest::for_bytes(source.as_bytes())),
        own: ObjectUuid::parse(OWN).unwrap(),
        base: Some(ObjectUuid::parse(BASE).unwrap()),
        extended_synonym: false,
        body: None,
        inherited: None,
        module_only: None,
    };
    assert_eq!(
        matching.languages_for(&prepared(&translated_form)),
        &languages
    );
    let stale = translated_form.replace("Organizație", "Companie");
    assert!(matching.languages_for(&prepared(&stale)).is_empty());
    for authored in [
        active_form.replace("<value>Organization", "<value>Custom organization"),
        active_form.replace("<id>4", "<id>1000000"),
        active_form.replace("<visible>true", "<visible>false"),
    ] {
        let proof = DetachedFormTranslationProof::from_authored_sources(
            &tree(&active_descriptor, &authored),
            &tree(&main_descriptor, &main_form),
            &translated,
            &languages,
        );
        assert!(proof.forms.is_empty());
    }
    let wrong_uuid = main_descriptor.replace(BASE, "f1000000-0000-4000-8000-000000000003");
    let proof = DetachedFormTranslationProof::from_authored_sources(
        &tree(&active_descriptor, active_form),
        &tree(&wrong_uuid, &main_form),
        &translated,
        &languages,
    );
    assert!(proof.forms.is_empty());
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
        let retained: &[&str] = if self.extended_synonym {
            &["Synonym", "FormType"]
        } else {
            &["FormType"]
        };
        let properties = adopted_properties(properties, self.base, retained)?;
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
