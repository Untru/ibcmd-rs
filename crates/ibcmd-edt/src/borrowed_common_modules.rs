//! EDT adoption controls for common modules, outside the pinned codec model.
use crate::{
    EdtError,
    borrowed_languages::{
        attribute, child, insert_before, leaf_text, namespace, remove_child, replace_child,
        require_unqualified_element, required_text, serialize, value,
    },
    bounded,
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{AttributeKind, XmlDocument, XmlElement, XmlNode, XmlReader};
use std::{collections::BTreeMap, fs, path::Path};

const EDT_NS: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass";
const EXT_NS: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass/extension";
const XSI_NS: &str = "http://www.w3.org/2001/XMLSchema-instance";
const XR_NS: &str = "http://v8.1c.ru/8.3/xcf/readable";

const CHECKED_FIELDS: [(&str, &str); 7] = [
    ("global", "Global"),
    ("clientManagedApplication", "ClientManagedApplication"),
    ("server", "Server"),
    ("externalConnection", "ExternalConnection"),
    ("clientOrdinaryApplication", "ClientOrdinaryApplication"),
    ("serverCall", "ServerCall"),
    ("returnValuesReuse", "ReturnValuesReuse"),
];

#[derive(Default)]
pub(crate) struct BorrowedCommonModules {
    adopted: Vec<AdoptedModule>,
    codec_inputs: BTreeMap<String, Vec<u8>>,
}

struct AdoptedModule {
    name: String,
    own: ObjectUuid,
    base: Option<ObjectUuid>,
    controls: ModuleControls,
}

#[derive(Default)]
struct ModuleControls {
    checked: Vec<&'static str>,
    module: bool,
    synonym: bool,
}

impl BorrowedCommonModules {
    pub(crate) fn read<'a>(
        paths: impl Iterator<Item = &'a str>,
        root: &Path,
    ) -> Result<Self, EdtError> {
        let mut modules = Self::default();
        for path in paths {
            let Some((folder, file)) = path
                .strip_prefix("CommonModules/")
                .and_then(|relative| relative.split_once('/'))
            else {
                continue;
            };
            if file.strip_suffix(".mdo") != Some(folder) {
                continue;
            }
            let input = fs::read(root.join(path)).map_err(EdtError::source)?;
            let document = XmlReader::from_slice(&input).map_err(EdtError::source)?;
            let adopted = AdoptedModule::read(&document, folder)
                .map_err(|error| EdtError::new(format!("{path}: {error}")))?;
            if let Some(bytes) = codec_input(&document, adopted.is_some())? {
                modules.codec_inputs.insert(path.to_owned(), bytes);
            }
            if let Some(mut module) = adopted {
                // A physical module body also records an extension when EDT omits the flag.
                module.controls.module |= root
                    .join("CommonModules")
                    .join(folder)
                    .join("Module.bsl")
                    .is_file();
                modules.adopted.push(module);
            }
        }
        Ok(modules)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.codec_inputs.is_empty()
    }

    pub(crate) fn codec_input(&self, path: &str) -> Option<&[u8]> {
        self.codec_inputs.get(path).map(Vec::as_slice)
    }

    pub(crate) fn write_codec_input(&self, root: &Path) -> Result<(), EdtError> {
        for (path, bytes) in &self.codec_inputs {
            fs::write(root.join(path), bytes).map_err(EdtError::source)?;
        }
        Ok(())
    }

    pub(crate) fn write_designer(&self, root: &Path) -> Result<(), EdtError> {
        for module in &self.adopted {
            let path = root
                .join("CommonModules")
                .join(format!("{}.xml", module.name));
            let raw = fs::read(&path).map_err(EdtError::source)?;
            fs::write(path, module.designer(&raw)?).map_err(EdtError::source)?;
        }
        Ok(())
    }
}

impl AdoptedModule {
    fn read(document: &XmlDocument, folder: &str) -> Result<Option<Self>, EdtError> {
        let root = document.root();
        let base = attribute(root, "extendedConfigurationObject");
        let belonging = child(root, "objectBelonging")?;
        let flags = child(root, "extension")?;
        if base.is_none() && belonging.is_none() && flags.is_none() {
            return Ok(None);
        }
        if root.name().local() != "CommonModule"
            || namespace(&[root], root.name().prefix()) != Some(EDT_NS)
            || belonging.map(leaf_text).transpose()?.as_deref() != Some("Adopted")
        {
            return Err(EdtError::new("invalid EDT CommonModule adoption"));
        }
        let name = required_text(root, "name")?;
        bounded::component(&name)?;
        if name != folder {
            return Err(EdtError::new("EDT CommonModule name differs from its path"));
        }
        let own = ObjectUuid::parse(
            attribute(root, "uuid").ok_or_else(|| EdtError::new("EDT CommonModule has no UUID"))?,
        )
        .map_err(EdtError::source)?;
        let base = base
            .map(ObjectUuid::parse)
            .transpose()
            .map_err(EdtError::source)?;
        if base.as_ref() == Some(&own) {
            return Err(EdtError::new("EDT CommonModule adopts itself"));
        }
        let flags = flags.ok_or_else(|| EdtError::new("EDT CommonModule has no adoption flags"))?;
        let controls = common_module_fields(root, flags)?;
        // EDT stores a synonym element for each language.
        let has_synonym = root
            .children()
            .iter()
            .any(|node| matches!(node, XmlNode::Element(field) if field.name().raw() == "synonym"));
        if has_synonym && !controls.synonym {
            return Err(EdtError::new(
                "EDT CommonModule synonym disagrees with the Extended synonym flag",
            ));
        }
        for (edt, designer) in CHECKED_FIELDS {
            if child(root, edt)?.is_some() && !controls.checked.contains(&designer) {
                return Err(EdtError::new(format!(
                    "uncontrolled CommonModule field {edt}"
                )));
            }
        }
        if child(root, "privileged")?.is_some() {
            return Err(EdtError::new("unsupported CommonModule extension field"));
        }
        Ok(Some(Self {
            name,
            own,
            base,
            controls,
        }))
    }

    fn designer(&self, bytes: &[u8]) -> Result<Vec<u8>, EdtError> {
        let document = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
        let root = document.root();
        let module = child(root, "CommonModule")?
            .ok_or_else(|| EdtError::new("generated XML has no CommonModule"))?;
        let properties = child(module, "Properties")?
            .ok_or_else(|| EdtError::new("generated CommonModule has no Properties"))?;
        if attribute(module, "uuid") != Some(self.own.to_string().as_str())
            || required_text(properties, "Name")? != self.name
            || child(properties, "ObjectBelonging")?.is_some()
            || child(properties, "ExtendedConfigurationObject")?.is_some()
        {
            return Err(EdtError::new(
                "generated CommonModule differs from the EDT binding",
            ));
        }
        let mut properties =
            insert_before(properties, "Name", value("ObjectBelonging", "Adopted")?)?;
        if let Some(base) = &self.base {
            let binding = value("ExtendedConfigurationObject", &base.to_string())?;
            properties = insert_before(&properties, "Global", binding)?;
        }
        for (_, field) in CHECKED_FIELDS {
            if !self.controls.checked.contains(&field) {
                properties = remove_child(&properties, field);
            }
        }
        if !self.controls.synonym {
            properties = remove_child(&properties, "Synonym");
        }
        properties = remove_child(&properties, "Privileged");
        let metadata = self.internal_info(root, module)?;
        let module = replace_child(module, properties);
        let module = if child(&module, "InternalInfo")?.is_some() {
            replace_child(&module, metadata)
        } else {
            insert_before(&module, "Properties", metadata)?
        };
        serialize(&document.with_root(replace_child(root, module)))
    }

    fn internal_info(
        &self,
        root: &XmlElement,
        module: &XmlElement,
    ) -> Result<XmlElement, EdtError> {
        if let Some(existing) = child(module, "InternalInfo")?
            && existing
                .children()
                .iter()
                .any(|node| !matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()))
        {
            return Err(EdtError::new(
                "unexpected generated CommonModule InternalInfo",
            ));
        }
        let states = [
            ("Synonym", self.controls.synonym),
            ("Module", self.controls.module),
        ];
        let has_states = states.iter().any(|(_, enabled)| *enabled);
        let mut header = if has_states {
            format!(r#"<InternalInfo xmlns:xr="{XR_NS}">"#)
        } else {
            "<InternalInfo>".to_owned()
        };
        for (property, enabled) in states {
            if enabled {
                header.push_str(&format!(
                    "\r\n\t\t\t<xr:PropertyState>\r\n\t\t\t\t<xr:Property>{property}</xr:Property>\r\n\t\t\t\t<xr:State>Extended</xr:State>\r\n\t\t\t</xr:PropertyState>"
                ));
            }
        }
        if has_states {
            header.push_str("\r\n\t\t");
        }
        header.push_str("</InternalInfo>");
        let document = XmlReader::from_slice(header.as_bytes()).map_err(EdtError::source)?;
        let info = document.root();
        if has_states && namespace(&[root, module], Some("xr")) == Some(XR_NS) {
            Ok(XmlElement::with_parts(
                info.name().clone(),
                Vec::new(),
                info.children().to_vec(),
            ))
        } else {
            Ok(info.clone())
        }
    }
}

fn common_module_fields(root: &XmlElement, flags: &XmlElement) -> Result<ModuleControls, EdtError> {
    require_unqualified_element(&[root], flags)?;
    let frames = [root, flags];
    let mut controls = flags
        .attributes()
        .iter()
        .filter(|entry| matches!(entry.kind(), AttributeKind::Ordinary(_)));
    let valid_type = controls.next().is_some_and(|entry| {
        matches!(entry.kind(), AttributeKind::Ordinary(name) if name.local() == "type"
            && name.prefix().is_some()
            && namespace(&frames, name.prefix()) == Some(XSI_NS))
            && entry
                .value()
                .split_once(':')
                .is_some_and(|(prefix, class)| {
                    class == "CommonModuleExtension"
                        && namespace(&frames, Some(prefix)) == Some(EXT_NS)
                })
    });
    if !valid_type || controls.next().is_some() {
        return Err(EdtError::new("invalid CommonModuleExtension type"));
    }
    let mut result = ModuleControls::default();
    let mut seen = std::collections::BTreeSet::new();
    for node in flags.children() {
        let field = match node {
            XmlNode::Element(field) => field,
            XmlNode::Text(text) if text.value().trim().is_empty() => continue,
            _ => return Err(EdtError::new("unsupported CommonModuleExtension content")),
        };
        require_unqualified_element(&frames, field)?;
        let tag = field.name().raw();
        if !seen.insert(tag) {
            return Err(EdtError::new(format!(
                "duplicate CommonModuleExtension flag {tag}"
            )));
        }
        let (expected, xml) = match tag {
            "extendedConfigurationObject" => ("Checked", None),
            "module" => {
                result.module = true;
                ("Extended", None)
            }
            "synonym" => {
                result.synonym = true;
                ("Extended", None)
            }
            _ => {
                let (_, xml) = CHECKED_FIELDS
                    .iter()
                    .find(|(edt, _)| *edt == tag)
                    .ok_or_else(|| {
                        EdtError::new(format!("unsupported CommonModuleExtension flag {tag}"))
                    })?;
                ("Checked", Some(*xml))
            }
        };
        if leaf_text(field)? != expected {
            return Err(EdtError::new(format!(
                "unsupported CommonModuleExtension value {tag}"
            )));
        }
        result.checked.extend(xml);
    }
    // EDT also stores adopted modules without a UUID binding. Preserve that
    // absence only when there is no Checked declaration for the binding.
    match (
        attribute(root, "extendedConfigurationObject").is_some(),
        seen.contains("extendedConfigurationObject"),
    ) {
        (true, false) => return Err(EdtError::new("EDT CommonModule binding is unchecked")),
        (false, true) => return Err(EdtError::new("EDT adopted CommonModule has no base UUID")),
        _ => {}
    }
    Ok(result)
}

fn codec_input(document: &XmlDocument, adopted: bool) -> Result<Option<Vec<u8>>, EdtError> {
    let root = document.root();
    if root.name().local() != "CommonModule"
        || namespace(&[root], root.name().prefix()) != Some(EDT_NS)
    {
        return Ok(None);
    }
    let attrs = root
        .attributes()
        .iter()
        .filter(|attr| {
            !adopted
                || match attr.kind() {
                    AttributeKind::Ordinary(name) => name.raw() != "extendedConfigurationObject",
                    AttributeKind::Namespace(prefix) => {
                        !matches!(attr.value(), XSI_NS | EXT_NS)
                            || prefix.as_deref() == root.name().prefix()
                    }
                }
        })
        .cloned()
        .collect();
    let bool_field = |tag| {
        tag == "privileged"
            || CHECKED_FIELDS
                .iter()
                .any(|(edt, _)| *edt == tag && tag != "returnValuesReuse")
    };
    let mut changed = adopted;
    let mut nodes = Vec::new();
    for node in root.children() {
        if let XmlNode::Element(element) = node {
            let name = element.name().raw();
            if adopted && matches!(name, "objectBelonging" | "extension") {
                continue;
            }
            if bool_field(name) {
                require_unqualified_element(&[root], element)?;
                child(root, name)?;
                if leaf_text(element)? == "false" {
                    // The EDT codec uses presence-only booleans. An explicit false is the same typed value as absence.
                    changed = true;
                    continue;
                }
            }
        }
        nodes.push(node.clone());
    }
    if !changed {
        return Ok(None);
    }
    let codec_root = XmlElement::with_parts(root.name().clone(), attrs, nodes);
    serialize(&document.with_root(codec_root)).map(Some)
}
