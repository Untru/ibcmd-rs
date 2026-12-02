use super::{ModelTreeChange, ModelTreeInput, located};
use crate::BslModelChange;
use crate::bsl::{Token, TokenKind, line_starts, tokenize};
use crate::inventory::{child, children};
use crate::xml_apply::rewrite;
use ibcmd_core::source_policy::SourceOperationPolicy;
use ibcmd_edt::{TranslationResource, TranslationSourceFormat, translation_resource};
use ibcmd_xml::{
    Attribute, AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlText, XmlWriter,
    source_tree::{SourceEntry, SourcePath},
};
use std::collections::{BTreeMap, BTreeSet};

const DESIGNER_METADATA_NAMESPACE: &str = "http://v8.1c.ru/8.3/MDClasses";
const DESIGNER_CORE_NAMESPACE: &str = "http://v8.1c.ru/8.1/data/core";
const DESIGNER_CONFIG_TYPE_NAMESPACE: &str = "http://v8.1c.ru/8.1/data/enterprise/current-config";
const DESIGNER_FORM_NAMESPACE: &str = "http://v8.1c.ru/8.3/xcf/logform";

pub(super) struct MetadataNode<'a> {
    pub qualified: String,
    pub dictionary_key: String,
    pub name: &'a str,
    pub name_node: &'a XmlElement,
    pub uuid: Option<String>,
    pub borrowed: Option<String>,
    pub global: bool,
}

pub(super) fn declarations<'a>(
    root: &'a XmlElement,
    format: TranslationSourceFormat,
    resource: &TranslationResource,
) -> Result<Vec<MetadataNode<'a>>, String> {
    let Some((collection, rest)) = resource.dictionary_path.as_str().split_once('/') else {
        return Ok(Vec::new());
    };
    let Some(kind) = kind_of_collection(collection) else {
        return Ok(Vec::new());
    };
    let Some((owner, _)) = rest.split_once('/') else {
        return Ok(Vec::new());
    };
    let key_prefix = resource.key_prefix.as_deref();
    if key_prefix.is_some_and(|prefix| !prefix.starts_with("Form.")) {
        return Ok(Vec::new());
    }
    let object = match format {
        TranslationSourceFormat::Edt => root,
        TranslationSourceFormat::DesignerXml => children(root)
            .next()
            .ok_or("metadata descriptor has no object")?,
    };
    if let Some(form) = key_prefix {
        return Ok(vec![metadata_node(
            object,
            format,
            &format!("{kind}.{owner}.Form"),
            &format!("{form}.Name"),
            "Form",
        )?]);
    }
    let root_node = metadata_node(object, format, kind, "Name", kind)?;
    let parent = root_node.qualified.clone();
    let mut found = vec![root_node];
    let nested = if format == TranslationSourceFormat::DesignerXml {
        child(object, "ChildObjects")
    } else {
        Some(object)
    };
    if let Some(nested) = nested {
        for item in children(nested) {
            let family = match (format, item.name().local()) {
                (TranslationSourceFormat::DesignerXml, "Attribute")
                | (TranslationSourceFormat::Edt, "attributes") => "Attribute",
                (TranslationSourceFormat::DesignerXml, "TabularSection")
                | (TranslationSourceFormat::Edt, "tabularSections") => "TabularSection",
                (TranslationSourceFormat::Edt, "forms") => "Form",
                _ => continue,
            };
            let mut current = metadata_node(
                item,
                format,
                &format!("{parent}.{family}"),
                "",
                item.name().local(),
            )?;
            current.dictionary_key = format!("{family}.{}.Name", current.name);
            if family == "TabularSection" {
                let attributes = if format == TranslationSourceFormat::DesignerXml {
                    child(item, "ChildObjects")
                } else {
                    Some(item)
                };
                if let Some(attributes) = attributes {
                    for attribute in children(attributes)
                        .filter(|item| matches!(item.name().local(), "Attribute" | "attributes"))
                    {
                        let mut member = metadata_node(
                            attribute,
                            format,
                            &format!("{}.Attribute", current.qualified),
                            "",
                            attribute.name().local(),
                        )?;
                        member.dictionary_key = format!(
                            "TabularSection.{}.Attribute.{}.Name",
                            current.name, member.name
                        );
                        found.push(member);
                    }
                }
            }
            found.push(current);
        }
    }
    Ok(found)
}

fn metadata_node<'a>(
    object: &'a XmlElement,
    format: TranslationSourceFormat,
    path: &str,
    key: &str,
    expected: &str,
) -> Result<MetadataNode<'a>, String> {
    if object.name().local() != expected {
        return Err(format!(
            "expected metadata object {expected}, got {}",
            object.name().local()
        ));
    }
    let (properties, name, adoption, global) = match format {
        TranslationSourceFormat::Edt => (object, "name", "extendedConfigurationObject", "global"),
        TranslationSourceFormat::DesignerXml => (
            child(object, "Properties").ok_or("metadata object has no Properties")?,
            "Name",
            "ExtendedConfigurationObject",
            "Global",
        ),
    };
    let name_node = child(properties, name).ok_or("metadata object has no name")?;
    let name = single_text(name_node).ok_or("metadata name must be plain text")?;
    let uuid = attribute(object, "uuid").map(|uuid| uuid.to_ascii_lowercase());
    let borrowed = child(properties, adoption)
        .and_then(single_text)
        .map(|uuid| uuid.to_ascii_lowercase());
    let global = child(properties, global).and_then(single_text) == Some("true");
    Ok(MetadataNode {
        qualified: format!("{path}.{name}"),
        dictionary_key: key.to_owned(),
        name,
        name_node,
        uuid,
        borrowed,
        global,
    })
}

fn single_text(element: &XmlElement) -> Option<&str> {
    match element.children() {
        [XmlNode::Text(text)] => Some(text.value()),
        [XmlNode::CData(text)] => Some(text.value()),
        _ => None,
    }
}

fn attribute<'a>(element: &'a XmlElement, name: &str) -> Option<&'a str> {
    element.attributes().iter().find_map(|attribute| {
        matches!(attribute.kind(), AttributeKind::Ordinary(qname) if qname.local() == name)
            .then_some(attribute.value())
    })
}

pub(super) fn is_source_xml(path: &SourcePath) -> bool {
    path.as_str()
        .rsplit_once('.')
        .is_some_and(|(_, extension)| matches!(extension, "xml" | "mdo" | "form" | "dcs" | "mxlx"))
        && !path.as_str().starts_with(".ibcmd-provenance/")
}

pub(super) fn owner_form(resource: &TranslationResource) -> Option<String> {
    form_from_segments(resource.dictionary_path.as_str())
}

pub(super) fn form_from_path(path: &SourcePath, format: TranslationSourceFormat) -> Option<String> {
    let path = path.as_str().strip_prefix("src/").unwrap_or(path.as_str());
    if matches!(format, TranslationSourceFormat::DesignerXml) && !path.ends_with("/Ext/Form.xml")
        || matches!(format, TranslationSourceFormat::Edt) && !path.ends_with("/Form.form")
    {
        return None;
    }
    form_from_segments(path)
}

fn form_from_segments(path: &str) -> Option<String> {
    let parts = path.split('/').collect::<Vec<_>>();
    if let ["CommonForms", name, ..] = parts.as_slice() {
        return Some(format!("CommonForm.{name}"));
    }
    if let [collection, owner, "Forms", form, ..] = parts.as_slice() {
        let kind = kind_of_collection(collection)?;
        return Some(format!("{kind}.{owner}.Form.{form}"));
    }
    None
}

pub(super) struct FileRenames<'a> {
    names: BTreeMap<String, &'a str>,
}

impl<'a> FileRenames<'a> {
    pub fn new(owners: &[&str], changes: &'a [ModelTreeChange]) -> Self {
        let mut names = BTreeMap::new();
        for owner in owners.iter().rev() {
            for change in changes.iter().filter(|change| change.owner == *owner) {
                names.insert(change.source.to_lowercase(), change.target.as_str());
            }
        }
        Self { names }
    }

    fn target(&self, name: &str) -> Option<&str> {
        self.names.get(&name.to_lowercase()).copied()
    }

    fn member(&self, name: &str) -> Option<&str> {
        self.target(name)?.rsplit('.').next()
    }

    fn qualified(&self, text: &str) -> Option<String> {
        let (namespace, raw) = text
            .split_once(':')
            .map_or(("", text), |(namespace, value)| (namespace, value));
        let (head, suffix) = raw.split_once('.')?;
        let kind = generated_kind(head).unwrap_or(head);
        let canonical = format!("{kind}.{suffix}");
        let mut candidate = canonical.as_str();
        loop {
            if let Some(new) = self.target(candidate) {
                let (_, new_tail) = new.split_once('.')?;
                let rest = &canonical[candidate.len()..];
                let prefix = if namespace.is_empty() {
                    String::new()
                } else {
                    format!("{namespace}:")
                };
                return Some(format!("{prefix}{head}.{new_tail}{rest}"));
            }
            candidate = candidate.rsplit_once('.')?.0;
            if !candidate.contains('.') {
                return None;
            }
        }
    }

    pub fn output_path(
        &self,
        path: &SourcePath,
        format: TranslationSourceFormat,
    ) -> Result<SourcePath, String> {
        let mut parts = path
            .as_str()
            .split('/')
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let start = usize::from(format == TranslationSourceFormat::Edt);
        if parts.len() < start + 2 || (start == 1 && parts[0] != "src") {
            return Ok(path.clone());
        }
        let Some(kind) = kind_of_collection(&parts[start]) else {
            return Ok(path.clone());
        };
        let original = parts[start + 1].clone();
        let (owner, extension) = original
            .split_once('.')
            .map_or((original.as_str(), ""), |(name, ext)| (name, ext));
        let original_owner = format!("{kind}.{owner}");
        if let Some(name) = self.member(&original_owner) {
            parts[start + 1] = file_segment(name, extension);
            if start == 1
                && let Some(descriptor) = parts.get_mut(start + 2)
                && *descriptor == format!("{owner}.mdo")
            {
                *descriptor = format!("{name}.mdo");
            }
        }
        if parts.get(start + 2).is_some_and(|folder| folder == "Forms")
            && let Some(form) = parts.get_mut(start + 3)
        {
            let (source, extension) = form
                .split_once('.')
                .map_or((form.as_str(), ""), |(name, ext)| (name, ext));
            if let Some(name) = self.member(&format!("{original_owner}.Form.{source}")) {
                *form = file_segment(name, extension);
            }
        }
        SourcePath::new(parts.join("/")).map_err(|error| error.to_string())
    }
}

fn file_segment(name: &str, extension: &str) -> String {
    if extension.is_empty() {
        name.to_owned()
    } else {
        format!("{name}.{extension}")
    }
}

fn kind_of_collection(collection: &str) -> Option<&'static str> {
    Some(match collection {
        "Catalogs" => "Catalog",
        "Documents" => "Document",
        "Enums" => "Enum",
        "DataProcessors" => "DataProcessor",
        "Reports" => "Report",
        "Constants" => "Constant",
        "InformationRegisters" => "InformationRegister",
        "AccumulationRegisters" => "AccumulationRegister",
        "CommonModules" => "CommonModule",
        "CommonForms" => "CommonForm",
        "CommonCommands" => "CommonCommand",
        "Subsystems" => "Subsystem",
        "Roles" => "Role",
        "Languages" => "Language",
        _ => return None,
    })
}

fn generated_kind(type_name: &str) -> Option<&'static str> {
    if matches!(
        type_name,
        "CatalogRef" | "CatalogObject" | "CatalogSelection" | "CatalogList" | "CatalogManager"
    ) {
        return Some("Catalog");
    }
    if matches!(
        type_name,
        "DocumentRef" | "DocumentObject" | "DocumentSelection" | "DocumentList" | "DocumentManager"
    ) {
        return Some("Document");
    }
    if matches!(type_name, "EnumRef" | "EnumManager") {
        return Some("Enum");
    }
    None
}

pub(super) fn rewrite_file(
    input: &ModelTreeInput<'_>,
    file: &SourceEntry,
    english: &str,
    renames: &FileRenames<'_>,
    methods: &[BslModelChange],
    base_methods: &[&[BslModelChange]],
) -> Result<Option<Vec<u8>>, String> {
    let document = XmlReader::from_slice(file.bytes()).map_err(|error| error.to_string())?;
    let root = document.root();
    let mut declarations_by_node = BTreeMap::new();
    let resource = translation_resource(input.format, input.owner, file.path())
        .map_err(|error| error.to_string())?;
    if let Some(resource) = &resource
        && resource.kind == ibcmd_edt::TranslationResourceKind::Metadata
    {
        for node in declarations(root, input.format, resource)? {
            if let Some(target) = renames
                .member(&node.qualified)
                .filter(|target| *target != node.name)
            {
                declarations_by_node.insert(node.name_node as *const XmlElement, target.to_owned());
            }
        }
    }
    let form = form_from_path(file.path(), input.format);
    let form_bindings = form
        .as_ref()
        .map_or_else(BTreeMap::new, |_| data_bindings(root, input.format));
    let base_events = designer_base_events(root, input.format);
    // EDT also uses defaultLanguage for a Checked flag inside the extension block.
    let configuration_scope = match (input.format, file.path().as_str()) {
        (TranslationSourceFormat::Edt, "src/Configuration/Configuration.mdo")
            if root.name().local() == "Configuration" =>
        {
            vec![root]
        }
        (TranslationSourceFormat::DesignerXml, "Configuration.xml") => {
            let configuration = children(root).find(|element| {
                element.name().local() == "Configuration"
                    && uses_namespace(element, &[root], DESIGNER_METADATA_NAMESPACE)
            });
            configuration
                .and_then(|configuration| {
                    let properties = children(configuration).find(|element| {
                        element.name().local() == "Properties"
                            && uses_namespace(
                                element,
                                &[configuration, root],
                                DESIGNER_METADATA_NAMESPACE,
                            )
                    })?;
                    Some(vec![properties, configuration, root])
                })
                .unwrap_or_default()
        }
        _ => Vec::new(),
    };
    let (script_variant, default_language, namespace) = match input.format {
        TranslationSourceFormat::Edt => ("scriptVariant", "defaultLanguage", ""),
        TranslationSourceFormat::DesignerXml => (
            "ScriptVariant",
            "DefaultLanguage",
            DESIGNER_METADATA_NAMESPACE,
        ),
    };
    let mut changed = false;
    let rewritten = rewrite(root, |original, parent, output| {
        let tag = original.name().local();
        let configuration_property = configuration_scope
            .first()
            .copied()
            .zip(parent)
            .is_some_and(|(properties, parent)| std::ptr::eq(properties, parent))
            && uses_namespace(original, &configuration_scope, namespace);
        let value = if let Some(target) = declarations_by_node.get(&(original as *const XmlElement))
        {
            Some(target.clone())
        } else if let Some(text) = single_text(original) {
            if configuration_property && tag == script_variant {
                Some("English".to_owned())
            } else if configuration_property && tag == default_language {
                Some(format!("Language.{english}"))
            } else if matches!(
                tag,
                "DataPath" | "dataPath" | "RowPictureDataPath" | "rowPictureDataPath"
            ) && form.is_some()
            {
                update_data_path(text, form.as_deref(), &form_bindings, renames)?
            } else if matches!(tag, "Event" | "event" | "Action" | "action" | "handler")
                && form.is_some()
            {
                form_handler(
                    text,
                    methods,
                    base_methods,
                    base_events.contains(&(original as *const XmlElement)),
                )?
            } else if let Some(name) = registration_path(original, parent, root, input.format, text)
            {
                renames.member(&name).map(str::to_owned)
            } else if let Some(target) = renames.qualified(text) {
                if reference_slot(tag, parent) {
                    Some(target)
                } else if matches!(
                    tag,
                    "Name" | "name" | "content" | "value" | "Comment" | "comment"
                ) {
                    None
                } else {
                    return Err(format!(
                        "unrecognized metadata reference in <{tag}>: {text}"
                    ));
                }
            } else {
                None
            }
        } else {
            None
        };
        if let Some(value) = value.filter(|value| single_text(original) != Some(value)) {
            output.retain(|node| !matches!(node, XmlNode::Text(_) | XmlNode::CData(_)));
            output.insert(0, XmlNode::Text(XmlText::new(value)));
            changed = true;
        }
        for child in output.iter_mut() {
            let XmlNode::Element(element) = child else {
                continue;
            };
            if !matches!(element.name().local(), "GeneratedType" | "Metadata") {
                continue;
            }
            let mut edited = false;
            let new = element
                .attributes()
                .iter()
                .map(|attribute| {
                    if let AttributeKind::Ordinary(name) = attribute.kind()
                        && name.local() == "name"
                        && let Some(value) = renames.qualified(attribute.value())
                        && value != attribute.value()
                    {
                        edited = true;
                        return Attribute::ordinary(name.clone(), value);
                    }
                    attribute.clone()
                })
                .collect::<Vec<_>>();
            if edited {
                *child = XmlNode::Element(XmlElement::with_parts(
                    element.name().clone(),
                    new,
                    element.children().to_vec(),
                ));
                changed = true;
            }
        }
        Ok(())
    })?;
    if !changed {
        return Ok(None);
    }
    XmlWriter::to_vec_with_policy(
        &document.with_root(rewritten),
        LexicalPolicy::Preserve,
        SourceOperationPolicy::Source,
    )
    .map(Some)
    .map_err(|error| error.to_string())
}

fn designer_base_events(
    root: &XmlElement,
    format: TranslationSourceFormat,
) -> BTreeSet<*const XmlElement> {
    let mut nodes = BTreeSet::new();
    if format != TranslationSourceFormat::DesignerXml
        || root.name().local() != "Form"
        || !uses_namespace(root, &[], DESIGNER_FORM_NAMESPACE)
    {
        return nodes;
    }
    // Native Designer exports the inherited form as a separate BaseForm snapshot.
    for base in children(root).filter(|node| {
        node.name().local() == "BaseForm" && uses_namespace(node, &[root], DESIGNER_FORM_NAMESPACE)
    }) {
        for events in children(base).filter(|node| {
            node.name().local() == "Events"
                && uses_namespace(node, &[base, root], DESIGNER_FORM_NAMESPACE)
        }) {
            nodes.extend(children(events).filter_map(|node| {
                (node.name().local() == "Event"
                    && uses_namespace(node, &[events, base, root], DESIGNER_FORM_NAMESPACE))
                .then_some(node as *const XmlElement)
            }));
        }
    }
    nodes
}

fn form_handler(
    text: &str,
    methods: &[BslModelChange],
    base_methods: &[&[BslModelChange]],
    base_event: bool,
) -> Result<Option<String>, String> {
    let source = text.to_lowercase();
    let find = |methods: &[BslModelChange]| {
        methods
            .iter()
            .position(|binding| binding.source.to_lowercase() == source)
    };
    let base = base_methods
        .iter()
        .find_map(|methods| find(methods).map(|index| &methods[index]));
    if base_event {
        return Ok(base.map(|binding| binding.target.clone()));
    }
    let local = find(methods).map(|index| &methods[index]);
    if let Some(base) = base
        && (base.source != base.target
            || local.is_some_and(|method| method.source != method.target))
        && local.is_none_or(|method| method.target != base.target)
    {
        return Err(format!("cannot verify inherited form handler {text:?}"));
    }
    Ok(local.map(|binding| binding.target.clone()))
}

fn uses_namespace(element: &XmlElement, ancestors: &[&XmlElement], expected: &str) -> bool {
    let prefix = element.name().prefix();
    if prefix.is_some() && expected.is_empty() {
        return false;
    }
    namespace_uri(element, ancestors, prefix).unwrap_or("") == expected
}

fn namespace_uri<'a>(
    element: &'a XmlElement,
    ancestors: &[&'a XmlElement],
    prefix: Option<&str>,
) -> Option<&'a str> {
    std::iter::once(element)
        .chain(ancestors.iter().copied())
        .find_map(|frame| {
            frame.attributes().iter().find_map(|attribute| {
                matches!(attribute.kind(), AttributeKind::Namespace(name) if name.as_deref() == prefix)
                    .then(|| attribute.value())
            })
        })
}

fn registration_path(
    node: &XmlElement,
    parent: Option<&XmlElement>,
    root: &XmlElement,
    format: TranslationSourceFormat,
    text: &str,
) -> Option<String> {
    if format != TranslationSourceFormat::DesignerXml || parent?.name().local() != "ChildObjects" {
        return None;
    }
    let class = node.name().local();
    let object = children(root).next()?;
    let metadata = object.name().local();
    if metadata == "Configuration" && class != "Form" {
        return Some(format!("{class}.{text}"));
    }
    if class == "Form" {
        let name = child(child(object, "Properties")?, "Name").and_then(single_text)?;
        return Some(format!("{metadata}.{name}.Form.{text}"));
    }
    None
}

fn reference_slot(tag: &str, parent: Option<&XmlElement>) -> bool {
    matches!(
        tag,
        "Type"
            | "type"
            | "MainTable"
            | "mainTable"
            | "Field"
            | "field"
            | "object"
            | "DefaultListForm"
            | "defaultListForm"
            | "DefaultObjectForm"
            | "defaultObjectForm"
            | "DefaultChoiceForm"
            | "defaultChoiceForm"
            | "AuxiliaryListForm"
            | "auxiliaryListForm"
            | "AuxiliaryObjectForm"
            | "auxiliaryObjectForm"
            | "AuxiliaryChoiceForm"
            | "auxiliaryChoiceForm"
            | "catalogs"
            | "documents"
            | "enums"
            | "dataProcessors"
            | "reports"
            | "commonForms"
            | "commonModules"
            | "commonCommands"
            | "informationRegisters"
            | "accumulationRegisters"
            | "constants"
            | "roles"
            | "subsystems"
            | "Owner"
            | "owner"
            | "RegisterRecords"
            | "registerRecords"
            | "DefaultRole"
            | "defaultRoles"
    ) || matches!(
        (tag, parent.map(|node| node.name().local())),
        ("content", Some("Subsystem"))
            | ("Item" | "item", Some("Content" | "content"))
            | ("types", Some("valueType" | "type"))
    )
}

struct FormBinding {
    owners: Vec<String>,
    resolved: bool,
}

fn update_data_path(
    text: &str,
    form: Option<&str>,
    bindings: &BTreeMap<String, FormBinding>,
    renames: &FileRenames<'_>,
) -> Result<Option<String>, String> {
    let Some((root, suffix)) = text.split_once('.') else {
        return Ok(None);
    };
    let root_key = root.to_lowercase();
    if let Some(binding) = bindings.get(&root_key) {
        let changes = |owner: &str| rename_data_member(root, suffix, owner, renames);
        if binding.resolved {
            return Ok(changes(&binding.owners[0]));
        }
        if binding.owners.iter().any(|owner| changes(owner).is_some()) {
            return Err(format!(
                "cannot resolve metadata owner for form data path {text:?}"
            ));
        }
        return Ok(None);
    }
    let conventional = matches!(root_key.as_str(), "object" | "объект")
        .then(|| form?.split_once(".Form.").map(|(owner, _)| owner))
        .flatten();
    Ok(conventional.and_then(|owner| rename_data_member(root, suffix, owner, renames)))
}

pub(super) fn rename_data_member(
    root: &str,
    suffix: &str,
    owner: &str,
    renames: &FileRenames<'_>,
) -> Option<String> {
    let (member, rest) = suffix
        .split_once('.')
        .map_or((suffix, ""), |(member, rest)| (member, rest));
    if let Some(new) = renames.member(&format!("{owner}.Attribute.{member}")) {
        return Some(if rest.is_empty() {
            format!("{root}.{new}")
        } else {
            format!("{root}.{new}.{rest}")
        });
    }
    let (row, tail) = rest
        .split_once('.')
        .map_or((rest, ""), |(row, tail)| (row, tail));
    let table = renames.member(&format!("{owner}.TabularSection.{member}"));
    let field = renames.member(&format!("{owner}.TabularSection.{member}.Attribute.{row}"));
    (table.is_some() || field.is_some()).then(|| {
        [root, table.unwrap_or(member), field.unwrap_or(row), tail]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(".")
    })
}

fn data_bindings(
    root: &XmlElement,
    format: TranslationSourceFormat,
) -> BTreeMap<String, FormBinding> {
    let Some((attributes, entry, type_container)) = form_attributes(root, format) else {
        return BTreeMap::new();
    };
    let mut bindings = BTreeMap::<String, FormBinding>::new();
    for node in children(attributes).filter(|node| node.name().local() == entry) {
        let Some(name) =
            attribute(node, "name").or_else(|| child(node, "name").and_then(single_text))
        else {
            continue;
        };
        let mut tables = Vec::new();
        let mut remaining = vec![node];
        while let Some(member) = remaining.pop() {
            if matches!(member.name().local(), "MainTable" | "mainTable")
                && let Some(table) = single_text(member)
            {
                tables.push(table.to_owned());
            }
            remaining.extend(children(member));
        }
        let binding = if tables.is_empty() {
            child(node, type_container)
                .and_then(|host| typed_form_binding(host, &[host, node, attributes, root], format))
        } else {
            Some(FormBinding {
                resolved: tables.len() == 1,
                owners: tables,
            })
        };
        if let Some(binding) = binding {
            bindings
                .entry(name.to_lowercase())
                .and_modify(|existing| {
                    existing.resolved = false;
                    existing.owners.extend(binding.owners.iter().cloned());
                })
                .or_insert(binding);
        }
    }
    bindings
}

fn form_attributes(
    root: &XmlElement,
    format: TranslationSourceFormat,
) -> Option<(&XmlElement, &'static str, &'static str)> {
    match format {
        TranslationSourceFormat::Edt => Some((root, "attributes", "valueType")),
        TranslationSourceFormat::DesignerXml => {
            Some((child(root, "Attributes")?, "Attribute", "Type"))
        }
    }
}

pub(super) fn form_object_bindings(
    file: &SourceEntry,
    format: TranslationSourceFormat,
) -> Result<BTreeMap<String, Option<String>>, String> {
    let document = XmlReader::from_slice(file.bytes()).map_err(|error| error.to_string())?;
    let root = document.root();
    let Some((attributes, entry, type_container)) = form_attributes(root, format) else {
        return Ok(BTreeMap::new());
    };
    let mut bindings = BTreeMap::new();
    for node in children(attributes).filter(|node| node.name().local() == entry) {
        let Some(name) =
            attribute(node, "name").or_else(|| child(node, "name").and_then(single_text))
        else {
            continue;
        };
        let typed = child(node, type_container)
            .and_then(|host| typed_form_binding(host, &[host, node, attributes, root], format))
            .filter(|binding| binding.resolved)
            .and_then(|binding| binding.owners.into_iter().next());
        bindings
            .entry(name.to_lowercase())
            .and_modify(|existing| *existing = None)
            .or_insert(typed);
    }
    Ok(bindings)
}

fn typed_form_binding(
    host: &XmlElement,
    ancestors: &[&XmlElement],
    format: TranslationSourceFormat,
) -> Option<FormBinding> {
    let mut owners = Vec::new();
    let mut types = 0;
    let mut resolved = false;
    for node in children(host)
        .filter(|node| matches!(node.name().local(), "types" | "Type" | "TypeSet" | "TypeId"))
    {
        types += 1;
        let Some(text) = single_text(node) else {
            continue;
        };
        let (prefix, raw) = text
            .split_once(':')
            .map_or((None, text), |(prefix, raw)| (Some(prefix), raw));
        let Some((family, name)) = raw.split_once('.') else {
            continue;
        };
        let Some(kind) = generated_kind(family) else {
            continue;
        };
        owners.push(format!("{kind}.{name}"));
        let measured_type = matches!(family, "CatalogObject" | "DocumentObject");
        let valid_type = match format {
            TranslationSourceFormat::Edt => {
                prefix.is_none()
                    && node.name().local() == "types"
                    && uses_namespace(node, ancestors, "")
            }
            TranslationSourceFormat::DesignerXml => {
                node.name().local() == "Type"
                    && uses_namespace(node, ancestors, DESIGNER_CORE_NAMESPACE)
                    && namespace_uri(node, ancestors, prefix)
                        == Some(DESIGNER_CONFIG_TYPE_NAMESPACE)
            }
        };
        resolved = measured_type && valid_type;
    }
    (!owners.is_empty()).then_some(FormBinding {
        resolved: types == 1 && resolved,
        owners,
    })
}

pub(super) fn interceptors(
    input: &ModelTreeInput<'_>,
    file: &SourcePath,
    text: &str,
    base_methods: Option<&[BslModelChange]>,
) -> Result<String, String> {
    let lines = line_starts(text);
    let tokens = tokenize(text, &lines).map_err(|error| located(input, file, error))?;
    let mut translated = text.to_owned();
    for (index, pair) in tokens.windows(2).enumerate().rev() {
        let TokenKind::Identifier(directive) = pair[1].kind else {
            continue;
        };
        if !pair[0].is_punctuation('&')
            || !matches!(
                directive.to_ascii_lowercase().as_str(),
                "before" | "after" | "instead" | "changeandvalidate"
            )
        {
            continue;
        }
        let Some(
            [
                Token {
                    kind: TokenKind::Punctuation('('),
                    ..
                },
                literal @ Token {
                    kind: TokenKind::String(method),
                    ..
                },
                Token {
                    kind: TokenKind::Punctuation(')'),
                    ..
                },
            ],
        ) = tokens.get(index + 2..index + 5)
        else {
            return Err(located(
                input,
                file,
                "an extension interceptor must name its base method literally",
            ));
        };
        let binding = base_methods
            .and_then(|methods| {
                methods
                    .iter()
                    .find(|binding| binding.source.to_lowercase() == method.to_lowercase())
            })
            .ok_or_else(|| {
                located(
                    input,
                    file,
                    format!("unresolved interceptor target {method:?}"),
                )
            })?;
        if binding.target != *method {
            translated.replace_range(literal.span.clone(), &format!("\"{}\"", binding.target));
        }
    }
    Ok(translated)
}
