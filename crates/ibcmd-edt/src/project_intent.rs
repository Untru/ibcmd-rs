use crate::{EdtError, borrowed_languages::namespace, codec};
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader, source_tree::SourceTree};
use std::collections::BTreeSet;

const MDCLASS: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass";
const EXTENSION: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass/extension";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

/// EDT configuration and host controls from one already captured source tree.
pub struct EdtProjectIntent<'a> {
    pub project_name: Option<String>,
    pub base_project: Option<&'a str>,
    pub extension: bool,
    /// Older source exports can describe their purpose without the full host controls.
    pub extension_purpose: bool,
}

/// Inspect project intent without opening or searching for a base project.
pub fn edt_project_intent(tree: &SourceTree) -> Result<EdtProjectIntent<'_>, EdtError> {
    let bytes = |path| {
        tree.entries()
            .binary_search_by(|entry| entry.path().as_str().cmp(path))
            .ok()
            .map(|index| tree.entries()[index].bytes())
    };
    let manifest =
        bytes("DT-INF/PROJECT.PMF").ok_or_else(|| EdtError::new("PROJECT.PMF missing"))?;
    let base_project =
        codec::project_base(std::str::from_utf8(manifest).map_err(EdtError::source)?)?;
    let project = bytes(".project")
        .map(|bytes| codec::eclipse_project(bytes, false))
        .transpose()?;
    let configuration = bytes("src/Configuration/Configuration.mdo")
        .ok_or_else(|| EdtError::new("missing EDT configuration descriptor"))?;
    let document = XmlReader::from_slice(configuration).map_err(EdtError::source)?;
    let root = document.root();
    let root_namespace = namespace(&[root], root.name().prefix());
    if root.name().local() != "Configuration"
        || if root.name().prefix().is_some() {
            root_namespace != Some(MDCLASS)
        } else {
            root_namespace.is_some_and(|uri| !uri.is_empty() && uri != MDCLASS)
        }
    {
        return Err(EdtError::new("expected an EDT configuration descriptor"));
    }

    let mut fields = BTreeSet::new();
    let mut extension = false;
    let mut extension_purpose = false;
    for node in root.children() {
        let XmlNode::Element(field) = node else {
            continue;
        };
        let tag = field.name().local();
        if !matches!(
            tag,
            "objectBelonging" | "configurationExtensionPurpose" | "extension"
        ) || !unqualified(&[root, field], field)
        {
            continue;
        }
        if !fields.insert(tag) {
            return Err(EdtError::new(format!(
                "duplicate EDT configuration control {tag}"
            )));
        }
        match tag {
            "objectBelonging" => extension |= scalar(field)?.trim() == "Adopted",
            "configurationExtensionPurpose" => {
                extension_purpose =
                    matches!(scalar(field)?.trim(), "Patch" | "Customization" | "AddOn");
            }
            "extension" => extension |= extension_flags(root, field)?,
            _ => unreachable!("configuration control names are matched above"),
        }
    }
    codec::validate_project_intent(
        base_project,
        project.as_ref().and_then(|project| project.nature),
        extension,
    )?;
    Ok(EdtProjectIntent {
        project_name: project.map(|project| project.name),
        base_project,
        extension,
        extension_purpose,
    })
}

fn unqualified(frames: &[&XmlElement], element: &XmlElement) -> bool {
    element.name().prefix().is_none() && namespace(frames, None).is_none_or(str::is_empty)
}

fn scalar(element: &XmlElement) -> Result<&str, EdtError> {
    if element
        .attributes()
        .iter()
        .any(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)))
    {
        return Err(EdtError::new(
            "unexpected EDT configuration control attributes",
        ));
    }
    match element.children() {
        [] => Ok(""),
        [XmlNode::Text(value)] => Ok(value.value()),
        _ => Err(EdtError::new(
            "expected a plain EDT configuration control value",
        )),
    }
}

fn extension_flags(root: &XmlElement, host: &XmlElement) -> Result<bool, EdtError> {
    let mut typed = false;
    for attr in host.attributes() {
        let AttributeKind::Ordinary(name) = attr.kind() else {
            continue;
        };
        let valid = name.local() == "type"
            && name.prefix().is_some()
            && namespace(&[root, host], name.prefix()) == Some(XSI)
            && attr.value().split_once(':').is_some_and(|(prefix, local)| {
                local == "ConfigurationExtension"
                    && namespace(&[root, host], Some(prefix)) == Some(EXTENSION)
            });
        if !valid || typed {
            return Err(EdtError::new("invalid EDT ConfigurationExtension type"));
        }
        typed = true;
    }
    if !typed {
        return Err(EdtError::new("missing EDT ConfigurationExtension type"));
    }
    let mut flags = BTreeSet::new();
    for node in host.children() {
        match node {
            XmlNode::Text(text) if text.value().trim().is_empty() => {}
            XmlNode::Element(flag)
                if unqualified(&[root, host, flag], flag)
                    && scalar(flag)? == "Checked"
                    && flags.insert(flag.name().local()) => {}
            _ => return Err(EdtError::new("invalid EDT ConfigurationExtension flag")),
        }
    }
    Ok(!flags.is_empty())
}
