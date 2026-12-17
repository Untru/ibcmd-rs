//! Typed transport for EDT language adoption fields beyond the pinned codec.
use crate::{EdtError, bounded};
use ibcmd_core::{identity::ObjectUuid, source_policy::SourceOperationPolicy};
use ibcmd_format_schema::configuration::EXTENSION_WITNESSED_FLAGS;
use ibcmd_xml::{
    AttributeKind, LexicalPolicy, QName, XmlDocument, XmlElement, XmlNode, XmlReader, XmlText,
    XmlWriter,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub(crate) const CONFIGURATION: &str = "Configuration/Configuration.mdo";
const EDT_EXTENSION_NAMESPACE: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass/extension";
const XSI_NAMESPACE: &str = "http://www.w3.org/2001/XMLSchema-instance";
const XR_NAMESPACE: &str = "http://v8.1c.ru/8.3/xcf/readable";

// Native XML writes these states after ContainedObject, in this order.
const EXTENDED_PROPERTIES: [(&str, &str); 7] = [
    ("managedApplicationModule", "ManagedApplicationModule"),
    ("sessionModule", "SessionModule"),
    ("externalConnectionModule", "ExternalConnectionModule"),
    ("commandInterface", "CommandInterface"),
    ("mainSectionCommandInterface", "MainSectionCommandInterface"),
    ("logo", "Logo"),
    ("splash", "Splash"),
];

#[derive(Default)]
pub(crate) struct BorrowedLanguages {
    pub(crate) codec_input: Option<Vec<u8>>,
    bindings: BTreeMap<String, LanguageBinding>,
    absent_extension_properties: Vec<&'static str>,
    extended_properties: BTreeSet<&'static str>,
    default_roles: Option<Vec<String>>,
}

struct LanguageBinding {
    own: ObjectUuid,
    base: Option<ObjectUuid>,
    has_synonym: bool,
}

impl BorrowedLanguages {
    pub(crate) fn read(configuration: &[u8]) -> Result<Self, EdtError> {
        let document = XmlReader::from_slice(configuration).map_err(EdtError::source)?;
        let root = document.root();
        let mut result = Self::default();
        let projected_flags = result.project_configuration_flags(root)?;
        for (edt, designer) in [
            ("modalityUseMode", "ModalityUseMode"),
            (
                "synchronousPlatformExtensionAndAddInCallUseMode",
                "SynchronousPlatformExtensionAndAddInCallUseMode",
            ),
            ("compatibilityMode", "CompatibilityMode"),
        ] {
            if child(root, edt)?.is_none() {
                result.absent_extension_properties.push(designer);
            }
        }
        let mut nodes = Vec::new();
        for node in root.children() {
            let XmlNode::Element(language) = node else {
                nodes.push(node.clone());
                continue;
            };
            if language.name().local() != "languages" {
                nodes.push(node.clone());
                continue;
            }
            require_unqualified_element(&[root], language)?;
            for node in language.children() {
                if let XmlNode::Element(control) = node
                    && matches!(
                        control.name().local(),
                        "name" | "synonym" | "languageCode" | "objectBelonging" | "extension"
                    )
                {
                    require_unqualified_element(&[root, language], control)?;
                }
            }
            let adoption = attribute(language, "extendedConfigurationObject");
            let belonging = child(language, "objectBelonging")?;
            let extension = child(language, "extension")?;
            if adoption.is_none() && belonging.is_none() && extension.is_none() {
                nodes.push(node.clone());
                continue;
            }

            if belonging.map(leaf_text).transpose()?.as_deref() != Some("Adopted") {
                return Err(EdtError::new(
                    "EDT language with extension controls must be Adopted",
                ));
            }
            validate_flags(
                root,
                language,
                extension.ok_or_else(|| {
                    EdtError::new("EDT adopted language is missing LanguageExtension flags")
                })?,
                adoption.is_some(),
            )?;
            let name = required_text(language, "name")?;
            if name.is_empty() {
                return Err(EdtError::new("EDT adopted language has an empty name"));
            }
            bounded::component(&name)?;
            let own = attribute(language, "uuid")
                .ok_or_else(|| EdtError::new("EDT adopted language is missing @uuid"))?;
            let own = ObjectUuid::parse(own).map_err(EdtError::source)?;
            let base = adoption
                .map(ObjectUuid::parse)
                .transpose()
                .map_err(EdtError::source)?;
            let binding = LanguageBinding {
                own,
                base,
                has_synonym: child(language, "synonym")?.is_some(),
            };
            if Some(own) == base || result.bindings.insert(name, binding).is_some() {
                return Err(EdtError::new(
                    "duplicate or self-referential adopted language",
                ));
            }

            let attributes = language
                .attributes()
                .iter()
                .filter(|attr| !matches!(attr.kind(), AttributeKind::Ordinary(name) if name.raw() == "extendedConfigurationObject"))
                .cloned()
                .collect();
            let children = language
                .children()
                .iter()
                .filter(|node| !matches!(node, XmlNode::Element(el) if matches!(el.name().raw(), "objectBelonging" | "extension")))
                .cloned()
                .collect();
            nodes.push(XmlNode::Element(XmlElement::with_parts(
                language.name().clone(),
                attributes,
                children,
            )));
        }
        // EDT's generated Configuration model defaults an omitted purpose to
        // Patch. Designer needs it explicitly for extension compilation (#1122).
        let implicit_patch = child(root, "configurationExtensionPurpose")?.is_none()
            && child(root, "objectBelonging")?
                .map(leaf_text)
                .transpose()?
                .as_deref()
                == Some("Adopted");
        if implicit_patch {
            nodes.push(XmlNode::Element(value(
                "configurationExtensionPurpose",
                "Patch",
            )?));
        }
        if !result.bindings.is_empty() || projected_flags.is_some() || implicit_patch {
            let mut input = root.with_children(nodes);
            if let Some(flags) = projected_flags {
                input = if flags
                    .children()
                    .iter()
                    .any(|node| matches!(node, XmlNode::Element(_)))
                {
                    replace_child(&input, flags)
                } else {
                    remove_child(&input, "extension")
                };
            }
            if result.default_roles.is_some() {
                input = remove_child(&input, "defaultRoles");
            }
            result.codec_input = Some(serialize(&document.with_root(input))?);
        }
        Ok(result)
    }

    fn project_configuration_flags(
        &mut self,
        root: &XmlElement,
    ) -> Result<Option<XmlElement>, EdtError> {
        let Some(flags) = child(root, "extension")? else {
            return Ok(None);
        };
        let mut projected = flags.clone();
        for (name, state) in configuration_flags(root, flags)? {
            match state {
                ConfigurationFlag::Checked => continue,
                ConfigurationFlag::ExtendedProperty(designer) => {
                    self.extended_properties.insert(designer);
                }
                ConfigurationFlag::ExtendedRoles => {
                    let mut roles = Vec::new();
                    for node in root.children() {
                        let XmlNode::Element(role) = node else {
                            continue;
                        };
                        if role.name().local() != "defaultRoles" {
                            continue;
                        }
                        require_unqualified_element(&[root], role)?;
                        let path = leaf_text(role)?;
                        let name = path
                            .strip_prefix("Role.")
                            .filter(|name| !name.is_empty() && !name.contains('.'))
                            .ok_or_else(|| EdtError::new("invalid EDT default role reference"))?;
                        bounded::component(name)?;
                        if roles.contains(&path) {
                            return Err(EdtError::new("duplicate EDT default role reference"));
                        }
                        roles.push(path);
                    }
                    self.default_roles = Some(roles);
                }
            }
            projected = remove_child(&projected, name);
        }
        Ok((projected != *flags).then_some(projected))
    }

    /// Restore the typed binding into newly generated, caller-owned Designer files.
    pub(crate) fn write_designer(&self, stage: &Path) -> Result<(), EdtError> {
        self.write_extension_root(stage)?;
        for (name, binding) in &self.bindings {
            let path = stage.join("Languages").join(format!("{name}.xml"));
            let bytes = fs::read(&path).map_err(EdtError::source)?;
            let document = XmlReader::from_slice(&bytes).map_err(EdtError::source)?;
            let root = document.root();
            let language = child(root, "Language")?
                .ok_or_else(|| EdtError::new("generated language descriptor is missing"))?;
            let expected_uuid = binding.own.to_string();
            if attribute(language, "uuid") != Some(expected_uuid.as_str()) {
                return Err(EdtError::new(
                    "generated language UUID does not match the EDT binding",
                ));
            }
            let properties = child(language, "Properties")?
                .ok_or_else(|| EdtError::new("generated language has no Properties"))?;
            if required_text(properties, "Name")? != *name
                || child(properties, "ObjectBelonging")?.is_some()
                || child(properties, "ExtendedConfigurationObject")?.is_some()
            {
                return Err(EdtError::new(
                    "generated language properties do not match the EDT binding",
                ));
            }

            let properties = if binding.has_synonym {
                properties.clone()
            } else {
                remove_child(properties, "Synonym")
            };
            let properties =
                insert_before(&properties, "Name", value("ObjectBelonging", "Adopted")?)?;
            let properties = if let Some(base) = binding.base {
                insert_before(
                    &properties,
                    "LanguageCode",
                    value("ExtendedConfigurationObject", &base.to_string())?,
                )?
            } else {
                properties
            };
            let language = replace_child(language, properties);
            let language = if child(&language, "InternalInfo")?.is_none() {
                let empty = XmlReader::from_slice(b"<InternalInfo/>").map_err(EdtError::source)?;
                insert_before(&language, "Properties", empty.root().clone())?
            } else {
                language
            };
            let updated = document.with_root(replace_child(root, language));
            fs::write(path, serialize(&updated)?).map_err(EdtError::source)?;
        }
        Ok(())
    }

    fn write_extension_root(&self, stage: &Path) -> Result<(), EdtError> {
        let path = stage.join("Configuration.xml");
        let source = fs::read(&path).map_err(EdtError::source)?;
        let document = XmlReader::from_slice(&source).map_err(EdtError::source)?;
        let root = document.root();
        let configuration = child(root, "Configuration")?
            .ok_or_else(|| EdtError::new("generated extension has no Configuration"))?;
        let mut properties = child(configuration, "Properties")?
            .ok_or_else(|| EdtError::new("generated extension has no Properties"))?
            .clone();
        if required_text(&properties, "ObjectBelonging")? != "Adopted" {
            return Err(EdtError::new(
                "generated configuration is missing its extension identity",
            ));
        }
        // Native Designer omits these inherited properties when EDT has no
        // local setting. The dense generic renderer supplies empty enums.
        for property in &self.absent_extension_properties {
            properties = remove_child(&properties, property);
        }
        if child(&properties, "DefaultRoles")?.is_none() {
            let roles = XmlReader::from_slice(b"<DefaultRoles/>").map_err(EdtError::source)?;
            properties = insert_before(&properties, "Vendor", roles.root().clone())?;
        }
        if let Some(roles) = &self.default_roles
            && !roles.is_empty()
        {
            if namespace(&[root, configuration], Some("xr")) != Some(XR_NAMESPACE)
                || namespace(&[root, configuration], Some("xsi")) != Some(XSI_NAMESPACE)
            {
                return Err(EdtError::new(
                    "generated extension lacks default role namespaces",
                ));
            }
            let reference = format!(
                r#"<xr:Item xmlns:xr="{XR_NAMESPACE}" xmlns:xsi="{XSI_NAMESPACE}" xsi:type="xr:MDObjectRef"/>"#
            );
            let reference =
                XmlReader::from_slice(reference.as_bytes()).map_err(EdtError::source)?;
            let reference = reference.root();
            let attrs: Vec<_> = reference
                .attributes()
                .iter()
                .filter(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)))
                .cloned()
                .collect();
            let mut nodes = Vec::new();
            for role in roles {
                nodes.push(XmlNode::Text(XmlText::new("\r\n\t\t\t\t")));
                nodes.push(XmlNode::Element(XmlElement::with_parts(
                    reference.name().clone(),
                    attrs.clone(),
                    vec![XmlNode::Text(XmlText::new(role))],
                )));
            }
            nodes.push(XmlNode::Text(XmlText::new("\r\n\t\t\t")));
            let list =
                child(&properties, "DefaultRoles")?.expect("inserted the default role container");
            properties = replace_child(&properties, list.with_children(nodes));
        }
        let mut configuration = replace_child(configuration, properties);
        if !self.extended_properties.is_empty() {
            let internal_info = child(&configuration, "InternalInfo")?
                .ok_or_else(|| EdtError::new("generated extension has no InternalInfo"))?;
            if namespace(&[root, &configuration, internal_info], Some("xr")) != Some(XR_NAMESPACE)
                || internal_info.children().iter().any(
                    |node| matches!(node, XmlNode::Element(child) if child.name().local() == "PropertyState"),
                )
            {
                return Err(EdtError::new("unexpected generated extension property states"));
            }
            let mut nodes = internal_info.children().to_vec();
            let closing_indent = if matches!(nodes.last(), Some(XmlNode::Text(text)) if text.value().trim().is_empty())
            {
                nodes.pop().expect("matched the trailing indentation")
            } else {
                XmlNode::Text(XmlText::new("\r\n\t\t"))
            };
            for (_, name) in EXTENDED_PROPERTIES {
                if !self.extended_properties.contains(name) {
                    continue;
                }
                let state =
                    XmlElement::new(QName::new("xr:PropertyState").map_err(EdtError::source)?)
                        .with_children(vec![
                            XmlNode::Text(XmlText::new("\r\n\t\t\t\t")),
                            XmlNode::Element(value("xr:Property", name)?),
                            XmlNode::Text(XmlText::new("\r\n\t\t\t\t")),
                            XmlNode::Element(value("xr:State", "Extended")?),
                            XmlNode::Text(XmlText::new("\r\n\t\t\t")),
                        ]);
                nodes.push(XmlNode::Text(XmlText::new("\r\n\t\t\t")));
                nodes.push(XmlNode::Element(state));
            }
            nodes.push(closing_indent);
            configuration = replace_child(&configuration, internal_info.with_children(nodes));
        }
        if let Some(roster) = child(&configuration, "ChildObjects")? {
            let ordered = ibcmd_xml::metadata::order_configuration_children(roster)
                .ok_or_else(|| EdtError::new("unsupported generated Configuration child roster"))?;
            configuration = replace_child(&configuration, ordered);
        }
        let rendered = document.with_root(replace_child(root, configuration));
        fs::write(path, serialize(&rendered)?).map_err(EdtError::source)?;
        Ok(())
    }
}

pub(crate) enum ConfigurationFlag {
    Checked,
    ExtendedProperty(&'static str),
    ExtendedRoles,
}

pub(crate) fn configuration_flags<'a>(
    root: &XmlElement,
    flags: &'a XmlElement,
) -> Result<BTreeMap<&'a str, ConfigurationFlag>, EdtError> {
    require_unqualified_element(&[root], flags)?;
    let frames = [root, flags];
    let mut attributes = flags
        .attributes()
        .iter()
        .filter(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)));
    let valid_type = attributes.next().is_some_and(|attr| {
        matches!(attr.kind(), AttributeKind::Ordinary(name) if name.local() == "type"
            && name.prefix().is_some()
            && namespace(&frames, name.prefix()) == Some(XSI_NAMESPACE))
            && attr.value().split_once(':').is_some_and(|(prefix, class)| {
                class == "ConfigurationExtension"
                    && namespace(&frames, Some(prefix)) == Some(EDT_EXTENSION_NAMESPACE)
            })
    });
    if !valid_type || attributes.next().is_some() {
        return Err(EdtError::new("invalid EDT ConfigurationExtension type"));
    }
    let mut states = BTreeMap::new();
    for node in flags.children() {
        let field = match node {
            XmlNode::Element(field) => field,
            XmlNode::Text(text) if text.value().trim().is_empty() => continue,
            _ => return Err(EdtError::new("unsupported ConfigurationExtension content")),
        };
        require_unqualified_element(&frames, field)?;
        let name = field.name().raw();
        let property = EXTENDED_PROPERTIES.iter().find(|(edt, _)| *edt == name);
        let state = match (name, leaf_text(field)?.as_str(), property) {
            (_, "Extended", Some((_, designer))) => ConfigurationFlag::ExtendedProperty(designer),
            ("defaultRoles", "Extended", None) => ConfigurationFlag::ExtendedRoles,
            (_, "Checked", None) if EXTENSION_WITNESSED_FLAGS.contains(&name) => {
                ConfigurationFlag::Checked
            }
            _ => {
                return Err(EdtError::new(format!(
                    "unsupported ConfigurationExtension state for {name}"
                )));
            }
        };
        if states.insert(name, state).is_some() {
            return Err(EdtError::new(format!(
                "duplicate ConfigurationExtension flag {name}"
            )));
        }
    }
    Ok(states)
}

fn validate_flags(
    root: &XmlElement,
    language: &XmlElement,
    flags: &XmlElement,
    has_base_uuid: bool,
) -> Result<(), EdtError> {
    let frames = [root, language, flags];
    let type_name = flags
        .attributes()
        .iter()
        .find_map(|attr| match attr.kind() {
            AttributeKind::Ordinary(name)
                if name.local() == "type"
                    && name.prefix().is_some_and(|prefix| {
                        namespace(&frames, Some(prefix)) == Some(XSI_NAMESPACE)
                    }) =>
            {
                Some(attr.value())
            }
            _ => None,
        });
    let valid_type = type_name
        .and_then(|value| value.split_once(':'))
        .is_some_and(|(prefix, name)| {
            name == "LanguageExtension"
                && namespace(&frames, Some(prefix)) == Some(EDT_EXTENSION_NAMESPACE)
        });
    let mut elements = 0;
    for node in flags.children() {
        match node {
            XmlNode::Element(control) => {
                require_unqualified_element(&frames, control)?;
                elements += 1;
            }
            XmlNode::Text(text) if text.value().trim().is_empty() => (),
            _ => return Err(EdtError::new("unsupported EDT LanguageExtension flags")),
        }
    }
    let binding = child(flags, "extendedConfigurationObject")?
        .map(leaf_text)
        .transpose()?;
    // EDT's MdObjectExtension defaults the binding control to None. An
    // explicit default and an omitted control both leave eIsSet false.
    // Third-party EDT extensions may also omit the base UUID attribute while
    // retaining `<extendedConfigurationObject>Checked</extendedConfigurationObject>`
    // (#1185); native builds emit an adopted Language without
    // `<ExtendedConfigurationObject>`, identical to `(false, None | Some("None"))`.
    let valid_binding = matches!(
        (has_base_uuid, binding.as_deref()),
        (true, Some("Checked")) | (false, None | Some("None" | "Checked"))
    );
    if !valid_type
        || !valid_binding
        || elements != 1 + usize::from(binding.is_some())
        || required_text(flags, "languageCode")? != "Checked"
        || flags
            .attributes()
            .iter()
            .filter(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)))
            .count()
            != 1
    {
        return Err(EdtError::new("unsupported EDT LanguageExtension flags"));
    }
    Ok(())
}

pub(super) fn require_unqualified_element(
    ancestors: &[&XmlElement],
    element: &XmlElement,
) -> Result<(), EdtError> {
    let default_namespace = namespace(&[element], None).or_else(|| namespace(ancestors, None));
    if element.name().prefix().is_some() || default_namespace.is_some_and(|uri| !uri.is_empty()) {
        return Err(EdtError::new(format!(
            "unexpected namespace for EDT language element {}",
            element.name().raw()
        )));
    }
    Ok(())
}

pub(super) fn namespace<'a>(frames: &[&'a XmlElement], prefix: Option<&str>) -> Option<&'a str> {
    frames.iter().rev().find_map(|element| {
        element.attributes().iter().find_map(|attr| {
            matches!(attr.kind(), AttributeKind::Namespace(name) if name.as_deref() == prefix)
                .then(|| attr.value())
        })
    })
}

pub(super) fn attribute<'a>(element: &'a XmlElement, tag: &str) -> Option<&'a str> {
    element.attributes().iter().find_map(|attr| {
        matches!(attr.kind(), AttributeKind::Ordinary(name) if name.raw() == tag)
            .then(|| attr.value())
    })
}

pub(super) fn child<'a>(
    element: &'a XmlElement,
    tag: &str,
) -> Result<Option<&'a XmlElement>, EdtError> {
    let mut matches = element.children().iter().filter_map(|node| match node {
        XmlNode::Element(child) if child.name().raw() == tag => Some(child),
        _ => None,
    });
    let first = matches.next();
    if matches.next().is_some() {
        return Err(EdtError::new(format!("duplicate language property {tag}")));
    }
    Ok(first)
}

pub(super) fn required_text(element: &XmlElement, tag: &str) -> Result<String, EdtError> {
    leaf_text(
        child(element, tag)?
            .ok_or_else(|| EdtError::new(format!("missing language property {tag}")))?,
    )
}

pub(super) fn leaf_text(element: &XmlElement) -> Result<String, EdtError> {
    if element.attributes().iter().any(|attr| {
        !matches!(attr.kind(), AttributeKind::Namespace(None)) || !attr.value().is_empty()
    }) {
        return Err(EdtError::new("unexpected attributes in language scalar"));
    }
    let mut result = String::new();
    for node in element.children() {
        let XmlNode::Text(text) = node else {
            return Err(EdtError::new("expected a plain language scalar"));
        };
        result.push_str(text.value());
    }
    Ok(result)
}

pub(super) fn value(tag: &str, text: &str) -> Result<XmlElement, EdtError> {
    Ok(XmlElement::new(QName::new(tag).map_err(EdtError::source)?)
        .with_children(vec![XmlNode::Text(XmlText::new(text))]))
}

pub(super) fn insert_before(
    parent: &XmlElement,
    following: &str,
    element: XmlElement,
) -> Result<XmlElement, EdtError> {
    let mut nodes = parent.children().to_vec();
    let index = nodes
        .iter()
        .position(|node| matches!(node, XmlNode::Element(el) if el.name().raw() == following))
        .ok_or_else(|| EdtError::new(format!("missing generated language property {following}")))?;
    let indent = index
        .checked_sub(1)
        .and_then(|position| match &nodes[position] {
            XmlNode::Text(text) if text.value().trim().is_empty() => Some(nodes[position].clone()),
            _ => None,
        });
    nodes.insert(index, XmlNode::Element(element));
    if let Some(indent) = indent {
        nodes.insert(index + 1, indent);
    }
    Ok(parent.with_children(nodes))
}

pub(super) fn replace_child(parent: &XmlElement, replacement: XmlElement) -> XmlElement {
    let mut nodes = parent.children().to_vec();
    if let Some(node) = nodes
        .iter_mut()
        .find(|node| matches!(node, XmlNode::Element(el) if el.name() == replacement.name()))
    {
        *node = XmlNode::Element(replacement);
    }
    parent.with_children(nodes)
}

pub(super) fn remove_child(parent: &XmlElement, name: &str) -> XmlElement {
    let mut nodes = Vec::with_capacity(parent.children().len());
    for node in parent.children() {
        if matches!(node, XmlNode::Element(element) if element.name().raw() == name) {
            if matches!(nodes.last(), Some(XmlNode::Text(text)) if text.value().trim().is_empty()) {
                nodes.pop();
            }
        } else {
            nodes.push(node.clone());
        }
    }
    parent.with_children(nodes)
}

pub(super) fn serialize(document: &XmlDocument) -> Result<Vec<u8>, EdtError> {
    XmlWriter::to_vec_with_policy(
        document,
        LexicalPolicy::Preserve,
        SourceOperationPolicy::Source,
    )
    .map_err(EdtError::source)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "a64183e6-bc97-40b6-adb7-d34642ec4698";
    const BASE: &str = "5e1de031-9c61-47ac-b146-9c87c0df392f";

    fn edt() -> String {
        format!(
            concat!(
                r#"<mdclass:Configuration xmlns:mdclass="http://g5.1c.ru/v8/dt/metadata/mdclass" xmlns:x="{0}" xmlns:m="{1}">"#,
                r#"<languages uuid="{2}" extendedConfigurationObject="{3}">"#,
                "<name>Russian</name><objectBelonging>Adopted</objectBelonging>",
                r#"<extension x:type="m:LanguageExtension">"#,
                "<extendedConfigurationObject>Checked</extendedConfigurationObject>",
                "<languageCode>Checked</languageCode></extension>",
                "<languageCode>ru</languageCode></languages></mdclass:Configuration>",
            ),
            XSI_NAMESPACE, EDT_EXTENSION_NAMESPACE, OWN, BASE
        )
    }

    #[test]
    fn typed_overlay_round_trips_language_identity_into_designer() {
        let result = BorrowedLanguages::read(edt().as_bytes()).unwrap();
        let sanitized = String::from_utf8_lossy(result.codec_input.as_ref().unwrap());
        assert!(sanitized.contains(&format!("<languages uuid=\"{OWN}\">")));
        assert!(sanitized.contains("<languageCode>ru</languageCode>"));
        assert!(!sanitized.contains("extendedConfigurationObject"));

        let temp = tempfile::tempdir().unwrap();
        let directory = temp.path().join("Languages");
        fs::create_dir(&directory).unwrap();
        let configuration = temp.path().join("Configuration.xml");
        fs::write(&configuration, b"<MetaDataObject><Configuration><Properties><ObjectBelonging>Adopted</ObjectBelonging><Vendor/><CompatibilityMode></CompatibilityMode><ModalityUseMode></ModalityUseMode><SynchronousPlatformExtensionAndAddInCallUseMode>Use</SynchronousPlatformExtensionAndAddInCallUseMode></Properties></Configuration></MetaDataObject>").unwrap();
        let language = directory.join("Russian.xml");
        let plain = format!(
            r#"<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses"><Language uuid="{OWN}"><Properties><Name>Russian</Name><Comment/><LanguageCode>ru</LanguageCode></Properties></Language></MetaDataObject>"#
        );
        fs::write(&language, plain.as_bytes()).unwrap();
        result.write_designer(temp.path()).unwrap();
        let extension = fs::read_to_string(&configuration).unwrap();
        assert!(extension.contains("<DefaultRoles/><Vendor/>"));
        assert!(!extension.contains("CompatibilityMode"));
        assert!(!extension.contains("ModalityUseMode"));
        assert!(!extension.contains("SynchronousPlatformExtensionAndAddInCallUseMode"));
        let emitted = fs::read_to_string(&language).unwrap();
        assert!(
            emitted
                .contains("<InternalInfo/><Properties><ObjectBelonging>Adopted</ObjectBelonging>")
        );
        assert!(emitted.contains(&format!(
            "<ExtendedConfigurationObject>{BASE}</ExtendedConfigurationObject><LanguageCode>ru"
        )));
        assert!(emitted.contains(&format!("<Language uuid=\"{OWN}\">")));
    }

    #[test]
    fn checked_adopted_language_can_omit_the_base_uuid() {
        let source = edt()
            .replace(&format!(r#" extendedConfigurationObject="{BASE}""#), "")
            .replace(
                "<extendedConfigurationObject>Checked</extendedConfigurationObject>",
                "",
            );
        let result = BorrowedLanguages::read(source.as_bytes()).unwrap();
        assert!(result.codec_input.is_some());

        let temp = tempfile::tempdir().unwrap();
        fs::create_dir(temp.path().join("Languages")).unwrap();
        fs::write(
            temp.path().join("Configuration.xml"),
            b"<MetaDataObject><Configuration><Properties><ObjectBelonging>Adopted</ObjectBelonging><Vendor/></Properties></Configuration></MetaDataObject>",
        ).unwrap();
        let language = temp.path().join("Languages/Russian.xml");
        fs::write(
            &language,
            format!(r#"<MetaDataObject><Language uuid="{OWN}"><Properties><Name>Russian</Name><LanguageCode>ru</LanguageCode></Properties></Language></MetaDataObject>"#),
        ).unwrap();
        result.write_designer(temp.path()).unwrap();
        let output = fs::read_to_string(language).unwrap();
        assert!(output.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
        assert!(!output.contains("ExtendedConfigurationObject"));
    }

    #[test]
    fn explicit_none_is_an_unset_binding_only_without_a_base_uuid() {
        let binding = "<extendedConfigurationObject>Checked</extendedConfigurationObject>";
        let unset = "<extendedConfigurationObject>None</extendedConfigurationObject>";
        let unbound = edt().replace(&format!(r#" extendedConfigurationObject="{BASE}""#), "");
        let explicit = unbound.replace(binding, unset);
        let canonical = unbound.replace(binding, "");
        let result = BorrowedLanguages::read(explicit.as_bytes()).unwrap();
        assert_eq!(
            result.codec_input,
            BorrowedLanguages::read(canonical.as_bytes())
                .unwrap()
                .codec_input
        );
        assert_eq!(result.bindings["Russian"].base, None);
        for invalid in [
            edt().replace(binding, unset),
            edt().replace(binding, ""),
            explicit.replace(unset, &unset.repeat(2)),
            explicit.replace(unset, "<other>None</other>"),
            explicit.replace(">None<", ">Extended<"),
            explicit.replace(">Checked<", ">None<"),
            explicit.replace(
                "</extension>",
                "<languageCode>Checked</languageCode></extension>",
            ),
        ] {
            assert!(BorrowedLanguages::read(invalid.as_bytes()).is_err());
        }
    }

    #[test]
    fn language_with_missing_uuid_accepts_checked_binding_without_base_uuid() {
        let unbound_checked =
            edt().replace(&format!(r#" extendedConfigurationObject="{BASE}""#), "");
        let unbound_omitted = unbound_checked.replace(
            "<extendedConfigurationObject>Checked</extendedConfigurationObject>",
            "",
        );
        let result = BorrowedLanguages::read(unbound_checked.as_bytes()).unwrap();
        assert_eq!(
            result.codec_input,
            BorrowedLanguages::read(unbound_omitted.as_bytes())
                .unwrap()
                .codec_input
        );
        assert_eq!(result.bindings["Russian"].base, None);

        let temp = tempfile::tempdir().unwrap();
        fs::create_dir(temp.path().join("Languages")).unwrap();
        fs::write(
            temp.path().join("Configuration.xml"),
            b"<MetaDataObject><Configuration><Properties><ObjectBelonging>Adopted</ObjectBelonging><Vendor/></Properties></Configuration></MetaDataObject>",
        )
        .unwrap();
        let language = temp.path().join("Languages/Russian.xml");
        fs::write(
            &language,
            format!(r#"<MetaDataObject><Language uuid="{OWN}"><Properties><Name>Russian</Name><LanguageCode>ru</LanguageCode></Properties></Language></MetaDataObject>"#),
        )
        .unwrap();
        result.write_designer(temp.path()).unwrap();
        let output = fs::read_to_string(language).unwrap();
        assert!(output.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
        assert!(!output.contains("ExtendedConfigurationObject"));
    }

    #[test]
    fn unknown_language_extension_fields_and_rebound_namespaces_fail_closed() {
        let source = edt();
        assert!(
            BorrowedLanguages::read(
                source
                    .replace("</extension>", "<other>Checked</other></extension>")
                    .as_bytes()
            )
            .is_err()
        );
        assert!(
            BorrowedLanguages::read(
                source
                    .replace(EDT_EXTENSION_NAMESPACE, "urn:lookalike")
                    .as_bytes()
            )
            .is_err()
        );
        assert!(BorrowedLanguages::read(source.replace(BASE, OWN).as_bytes()).is_err());
    }

    #[test]
    fn language_extension_controls_require_their_measured_namespaces() {
        let source = edt();
        for invalid in [
            source.replace(
                "<extension x:type=",
                &format!(r#"<extension xmlns="{XSI_NAMESPACE}" type="#),
            ),
            source.replace(
                "<extension x:type=",
                r#"<extension xmlns="urn:foreign" x:type="#,
            ),
            source.replace("<languages ", r#"<languages xmlns="urn:foreign" "#),
            source.replace(
                "<mdclass:Configuration ",
                r#"<mdclass:Configuration xmlns="urn:foreign" "#,
            ),
            source
                .replace("<languages ", "<m:languages ")
                .replace("</languages>", "</m:languages>"),
            source.replace(
                "<languageCode>Checked",
                r#"<languageCode xmlns="urn:foreign">Checked"#,
            ),
        ] {
            assert!(
                BorrowedLanguages::read(invalid.as_bytes()).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn language_extension_controls_accept_explicit_empty_default_namespace() {
        let source = edt()
            .replace(
                "<mdclass:Configuration ",
                r#"<mdclass:Configuration xmlns="urn:foreign" "#,
            )
            .replace("<languages ", r#"<languages xmlns="" "#)
            .replace("<languageCode>Checked", r#"<languageCode xmlns="">Checked"#);
        let result = BorrowedLanguages::read(source.as_bytes()).unwrap();
        assert_eq!(result.bindings.len(), 1);
    }
}
