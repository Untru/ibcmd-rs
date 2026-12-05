//! Adopted descriptors whose controlled properties have direct XML projections.
use crate::{
    EdtError,
    borrowed_enum_values::EnumValues,
    borrowed_form,
    borrowed_languages::{
        attribute, child, insert_before, leaf_text, namespace, remove_child, replace_child,
        require_unqualified_element, required_text, serialize, value,
    },
    borrowed_type, bounded,
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader};
use morph1c_core::{ir::FormBody, version::FormatVersion};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const MDCLASS: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass";
const EXTENSION: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass/extension";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const CORE: &str = "http://g5.1c.ru/v8/dt/mcore";
const XR: &str = "http://v8.1c.ru/8.3/xcf/readable";

struct Shape {
    kind: &'static str,
    directory: &'static str,
    checked: Option<(&'static str, &'static str)>,
}

const SHAPES: [Shape; 10] = [
    Shape {
        kind: "CommandGroup",
        directory: "CommandGroups",
        checked: Some(("category", "Category")),
    },
    Shape {
        kind: "CommonForm",
        directory: "CommonForms",
        checked: None,
    },
    Shape {
        kind: "CommonPicture",
        directory: "CommonPictures",
        checked: None,
    },
    Shape {
        kind: "DefinedType",
        directory: "DefinedTypes",
        checked: None,
    },
    Shape {
        kind: "Enum",
        directory: "Enums",
        checked: None,
    },
    Shape {
        kind: "EventSubscription",
        directory: "EventSubscriptions",
        checked: None,
    },
    Shape {
        kind: "FunctionalOption",
        directory: "FunctionalOptions",
        checked: Some(("location", "Location")),
    },
    Shape {
        kind: "Report",
        directory: "Reports",
        checked: None,
    },
    Shape {
        kind: "Role",
        directory: "Roles",
        checked: None,
    },
    Shape {
        kind: "StyleItem",
        directory: "StyleItems",
        checked: Some(("type", "Type")),
    },
];

struct ExtensionBlock {
    edt: &'static str,
    designer: &'static str,
    input: &'static str,
    output: &'static str,
}

const ROLE_BLOCKS: &[ExtensionBlock] = &[ExtensionBlock {
    edt: "rights",
    designer: "Rights",
    input: "Rights.rights",
    output: "Rights.xml",
}];
const MANAGER_MODULE: ExtensionBlock = ExtensionBlock {
    edt: "managerModule",
    designer: "ManagerModule",
    input: "ManagerModule.bsl",
    output: "ManagerModule.bsl",
};
const REPORT_BLOCKS: &[ExtensionBlock] = &[
    ExtensionBlock {
        edt: "objectModule",
        designer: "ObjectModule",
        input: "ObjectModule.bsl",
        output: "ObjectModule.bsl",
    },
    MANAGER_MODULE,
];
const ENUM_BLOCKS: &[ExtensionBlock] = &[MANAGER_MODULE];

fn known_blocks(kind: &str) -> &'static [ExtensionBlock] {
    match kind {
        "Role" => ROLE_BLOCKS,
        "Enum" => ENUM_BLOCKS,
        "Report" => REPORT_BLOCKS,
        _ => &[],
    }
}

#[derive(Default)]
pub(crate) struct BorrowedDescriptors {
    descriptors: BTreeMap<String, Descriptor>,
    base_forms: BTreeMap<String, FormBody>,
}

struct Descriptor {
    shape: &'static Shape,
    name: String,
    own: ObjectUuid,
    base: ObjectUuid,
    input: Vec<u8>,
    extended_content: bool,
    enum_values: Option<EnumValues>,
    extended_synonym: bool,
    extended_blocks: BTreeSet<&'static str>,
}

impl BorrowedDescriptors {
    pub(crate) fn read<'a>(
        paths: impl Iterator<Item = &'a str>,
        root: &Path,
        version: FormatVersion,
    ) -> Result<Self, EdtError> {
        let mut result = Self::default();
        let paths: BTreeSet<_> = paths.collect();
        for &path in &paths {
            let Some((directory, entry)) = path.split_once('/') else {
                continue;
            };
            let Some(shape) = SHAPES.iter().find(|shape| shape.directory == directory) else {
                continue;
            };
            let Some((folder, file)) = entry.split_once('/') else {
                continue;
            };
            if file.strip_suffix(".mdo") != Some(folder) {
                continue;
            }
            let bytes = fs::read(root.join(path)).map_err(EdtError::source)?;
            if let Some(descriptor) = Descriptor::read(shape, folder, &bytes)
                .map_err(|error| EdtError::new(format!("{path}: {error}")))?
            {
                if shape.kind == "CommonPicture"
                    && fs::read_dir(root.join(directory).join(folder))
                        .map_err(EdtError::source)?
                        .any(|entry| {
                            entry.is_err() || entry.is_ok_and(|entry| entry.file_name() != file)
                        })
                {
                    return Err(EdtError::new(format!(
                        "{path}: unsupported adopted picture body"
                    )));
                }
                if descriptor.shape.kind == "CommonForm" {
                    let relative = format!("{directory}/{folder}/BaseForm/Form.form");
                    if !paths.contains(relative.as_str()) {
                        return Err(EdtError::new(format!(
                            "missing exact adopted base form path {relative}"
                        )));
                    }
                    let bytes = borrowed_form::read(&root.join(&relative), version)
                        .map_err(|error| EdtError::new(format!("{relative}: {error}")))?;
                    result.base_forms.insert(relative, bytes);
                }
                for block in known_blocks(shape.kind) {
                    let sidecar = format!("{directory}/{folder}/{}", block.input);
                    if paths.contains(sidecar.as_str())
                        != descriptor.extended_blocks.contains(block.designer)
                    {
                        return Err(EdtError::new(format!(
                            "{path}: adopted {} state and sidecar disagree ({sidecar})",
                            block.designer
                        )));
                    }
                }
                result.descriptors.insert(path.to_owned(), descriptor);
            }
        }
        Ok(result)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.descriptors.is_empty()
    }

    pub(crate) fn codec_input(&self, path: &str) -> Option<&[u8]> {
        self.descriptors
            .get(path)
            .map(|entry| entry.input.as_slice())
    }

    pub(crate) fn base_form_paths(&self) -> impl Iterator<Item = &str> {
        self.base_forms.keys().map(String::as_str)
    }

    pub(crate) fn consumed_base_form(&self, path: &str) -> bool {
        self.base_forms.contains_key(path)
    }

    pub(crate) fn write_codec_input(&self, root: &Path) -> Result<(), EdtError> {
        for (path, entry) in &self.descriptors {
            fs::write(root.join(path), &entry.input).map_err(EdtError::source)?;
        }
        for path in self.base_form_paths() {
            fs::remove_file(root.join(path)).map_err(EdtError::source)?;
        }
        Ok(())
    }

    pub(crate) fn write_designer(
        &self,
        root: &Path,
        version: FormatVersion,
    ) -> Result<(), EdtError> {
        for entry in self.descriptors.values() {
            let path = root
                .join(entry.shape.directory)
                .join(format!("{}.xml", entry.name));
            let bytes = fs::read(&path).map_err(EdtError::source)?;
            fs::write(path, entry.designer(&bytes)?).map_err(EdtError::source)?;
            for block in known_blocks(entry.shape.kind) {
                let file = root
                    .join(entry.shape.directory)
                    .join(&entry.name)
                    .join("Ext")
                    .join(block.output);
                if file.is_file() != entry.extended_blocks.contains(block.designer) {
                    return Err(EdtError::new(format!(
                        "generated adopted {} sidecar disagrees with the declared state",
                        block.designer
                    )));
                }
            }
            if entry.shape.kind == "CommonForm" {
                let base = format!("CommonForms/{}/BaseForm/Form.form", entry.name);
                let output = root
                    .join("CommonForms")
                    .join(&entry.name)
                    .join("Ext/Form.xml");
                borrowed_form::attach(&output, &self.base_forms[&base], entry.own, version)
                    .map_err(|error| EdtError::new(format!("{base}: {error}")))?;
            }
        }
        Ok(())
    }
}

impl Descriptor {
    fn read(shape: &'static Shape, folder: &str, bytes: &[u8]) -> Result<Option<Self>, EdtError> {
        let document = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
        let root = document.root();
        let base = attribute(root, "extendedConfigurationObject");
        let belonging = child(root, "objectBelonging")?;
        let controls = child(root, "extension")?;
        if base.is_none() && belonging.is_none() && controls.is_none() {
            return Ok(None);
        }
        if root.name().local() != shape.kind
            || namespace(&[root], root.name().prefix()) != Some(MDCLASS)
            || belonging.map(leaf_text).transpose()?.as_deref() != Some("Adopted")
        {
            return Err(EdtError::new("invalid EDT descriptor adoption"));
        }
        let name = required_text(root, "name")?;
        bounded::component(&name)?;
        if name != folder {
            return Err(EdtError::new(
                "adopted descriptor name does not match its path",
            ));
        }
        let uuid = |text: Option<&str>| {
            ObjectUuid::parse(
                text.ok_or_else(|| EdtError::new("adopted descriptor is missing a UUID"))?,
            )
            .map_err(EdtError::source)
        };
        let own = uuid(attribute(root, "uuid"))?;
        let base = uuid(base)?;
        if own == base {
            return Err(EdtError::new("self-referential adopted descriptor UUID"));
        }
        let controls = controls
            .ok_or_else(|| EdtError::new("adopted descriptor is missing extension controls"))?;
        let (extended_content, extended_synonym, extended_blocks) =
            Self::validate_controls(shape, root, controls)?;
        // In the witnessed adopted forms and enumerations EDT can spell the true
        // default explicitly, while Designer omits it. A local override
        // needs a different property-state projection.
        if matches!(shape.kind, "CommonForm" | "Enum")
            && let Some(commands) = child(root, "useStandardCommands")?
            && leaf_text(commands)? != "true"
        {
            return Err(EdtError::new(
                "unsupported adopted standard command override",
            ));
        }
        let checked_type = if shape.kind == "DefinedType" {
            let extension = child(controls, "typeExtension")?
                .ok_or_else(|| EdtError::new("adopted DefinedType lacks typeExtension"))?;
            Some(borrowed_type::checked_type(root, controls, extension)?)
        } else {
            None
        };
        if shape.kind == "CommandGroup" {
            let category = child(root, "category")?.map(leaf_text).transpose()?;
            match category.as_deref() {
                Some(
                    "NavigationPanel" | "FormNavigationPanel" | "ActionsPanel" | "FormCommandBar",
                ) => (),
                Some(value) if !value.trim().is_empty() => {
                    return Err(EdtError::new(format!(
                        "unsupported adopted command group category {value}"
                    )));
                }
                _ => return Err(EdtError::new("adopted command group has no category value")),
            }
        }
        let prepared_enum = (shape.kind == "Enum")
            .then(|| EnumValues::prepare(root))
            .transpose()?;
        let codec_root = prepared_enum.as_ref().map_or(root, |(root, _)| root);
        let mut sparse = remove_child(&remove_child(codec_root, "extension"), "objectBelonging");
        if checked_type.is_some() {
            sparse = remove_child(&sparse, "type");
        }
        if shape.kind == "EventSubscription" {
            let source = child(root, "source")?.ok_or_else(|| {
                EdtError::new("adopted event subscription lacks its source marker")
            })?;
            require_unqualified_element(&[root], source)?;
            if !leaf_text(source)?.is_empty() {
                return Err(EdtError::new(
                    "unsupported nonempty source in adopted event subscription",
                ));
            }
            sparse = remove_child(&sparse, "source");
        }
        let retained = if extended_content {
            Some("content")
        } else {
            shape.checked.map(|(edt, _)| edt)
        };
        for node in sparse.children() {
            if let XmlNode::Element(field) = node {
                require_unqualified_element(&[root], field)?;
                let name = field.name().raw();
                let documented = matches!(name, "name" | "comment")
                    || matches!(
                        (shape.kind, name),
                        ("DefinedType" | "Report" | "Enum", "producedTypes")
                            | ("CommonForm" | "Enum", "useStandardCommands")
                            | ("Enum", "enumValues")
                    )
                    || extended_synonym && name == "synonym"
                    || Some(name) == retained;
                if !documented {
                    return Err(EdtError::new(format!(
                        "unsupported adopted descriptor property {}",
                        field.name().raw()
                    )));
                }
            }
        }
        if shape.kind == "Enum"
            && sparse.children().iter().any(
                |node| matches!(node, XmlNode::Element(field) if field.name().raw() == "synonym"),
            ) != extended_synonym
        {
            return Err(EdtError::new(
                "adopted enum synonym and extension state disagree",
            ));
        }
        let mut attrs: Vec<_> = sparse
            .attributes()
            .iter()
            .filter(|attr| match attr.kind() {
                AttributeKind::Ordinary(name) => name.raw() != "extendedConfigurationObject",
                AttributeKind::Namespace(_) => attr.value() != EXTENSION && attr.value() != XSI,
            })
            .cloned()
            .collect();
        let mut nodes = sparse.children().to_vec();
        if shape.kind == "EventSubscription" {
            // Notify preserves notification of the inherited source, not an
            // owned source or handler. The ordinary codec requires all three.
            for tag in ["source", "event", "handler"] {
                nodes.push(XmlNode::Element(value(tag, "")?));
            }
        }
        if let Some(checked_type) = checked_type {
            nodes.push(XmlNode::Element(checked_type));
        }
        if extended_content {
            let mut content = BTreeSet::new();
            for node in sparse.children() {
                if let XmlNode::Element(field) = node
                    && field.name().raw() == "content"
                {
                    let reference = leaf_text(field)?;
                    if reference.trim().is_empty()
                        || reference.trim() != reference
                        || !content.insert(reference)
                    {
                        return Err(EdtError::new(
                            "invalid adopted functional option content reference",
                        ));
                    }
                }
            }
            if content.is_empty() {
                return Err(EdtError::new("extended functional option has no content"));
            }
            // The inherited location is absent in EDT for this shape. The
            // ordinary codec requires a location; this empty slot is projected
            // away again when writing the adopted descriptor.
            nodes.push(XmlNode::Element(value("location", "")?));
        } else if shape.kind == "FunctionalOption" {
            let location = required_text(root, "location")?;
            if location.trim().is_empty() || location.trim() != location {
                return Err(EdtError::new(
                    "adopted functional option has an invalid location",
                ));
            }
        }
        if shape.kind == "StyleItem" {
            // The ordinary codec requires a value even when an adopted style
            // controls only its type. Value is removed from the Designer projection.
            let kind = child(&sparse, "type")?.map(leaf_text).transpose()?;
            let placeholder = match kind.as_deref() {
                Some("Font") => {
                    r#"<value xsi:type="core:FontValue"><value xsi:type="core:FontDef"><faceName>Arial</faceName><height>10.0</height></value></value>"#
                }
                Some("Color") | None => {
                    r#"<value xsi:type="core:ColorValue"><value xsi:type="core:ColorRef"><color>Palette.Blue</color></value></value>"#
                }
                _ => return Err(EdtError::new("unsupported adopted style type")),
            };
            let typed =
                format!(r#"<stage xmlns:core="{CORE}" xmlns:xsi="{XSI}">{placeholder}</stage>"#);
            let typed = XmlReader::from_slice(typed.as_bytes()).map_err(EdtError::source)?;
            let typed = typed.root();
            attrs.retain(|attr| !matches!(attr.kind(), AttributeKind::Namespace(Some(prefix)) if prefix == "core" || prefix == "xsi"));
            attrs.extend(typed.attributes().iter().cloned());
            nodes.extend_from_slice(typed.children());
        }
        let sparse = XmlElement::with_parts(sparse.name().clone(), attrs, nodes);
        let input = serialize(&document.with_root(sparse))?;
        Ok(Some(Self {
            shape,
            name,
            own,
            base,
            input,
            extended_content,
            enum_values: prepared_enum.map(|(_, values)| values),
            extended_synonym,
            extended_blocks,
        }))
    }

    fn validate_controls(
        shape: &Shape,
        root: &XmlElement,
        controls: &XmlElement,
    ) -> Result<(bool, bool, BTreeSet<&'static str>), EdtError> {
        require_unqualified_element(&[root], controls)?;
        let frames = [root, controls];
        let mut attrs = controls
            .attributes()
            .iter()
            .filter(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)));
        let valid_type = attrs.next().is_some_and(|attr| {
            matches!(attr.kind(), AttributeKind::Ordinary(name) if name.local() == "type"
                && name.prefix().is_some()
                && namespace(&frames, name.prefix()) == Some(XSI))
                && attr.value().split_once(':').is_some_and(|(prefix, name)| {
                    name.strip_suffix("Extension") == Some(shape.kind)
                        && namespace(&frames, Some(prefix)) == Some(EXTENSION)
                })
        });
        if !valid_type || attrs.next().is_some() {
            return Err(EdtError::new("invalid adopted descriptor extension type"));
        }
        let mut binding_checked = false;
        let mut property_checked = false;
        let mut extended_content = false;
        let mut extended_form = false;
        let mut source_notify = false;
        let mut extended_synonym = false;
        let mut extended_blocks = BTreeSet::new();
        for node in controls.children() {
            let field = match node {
                XmlNode::Element(field) => field,
                XmlNode::Text(text) if text.value().trim().is_empty() => continue,
                _ => {
                    return Err(EdtError::new(
                        "invalid adopted descriptor extension content",
                    ));
                }
            };
            require_unqualified_element(&frames, field)?;
            let name = field.name().raw();
            if shape.kind == "DefinedType" && name == "typeExtension" {
                // The typed control is validated separately, including duplicates.
                continue;
            }
            if let Some(block) = known_blocks(shape.kind)
                .iter()
                .find(|block| block.edt == name)
            {
                if leaf_text(field)? != "Extended" || !extended_blocks.insert(block.designer) {
                    return Err(EdtError::new(format!(
                        "invalid adopted descriptor state for {name}"
                    )));
                }
                continue;
            }
            if shape.kind == "Enum" && name == "synonym" {
                if extended_synonym || leaf_text(field)? != "Extended" {
                    return Err(EdtError::new("invalid adopted enum synonym state"));
                }
                extended_synonym = true;
                continue;
            }
            if shape.kind == "EventSubscription" && name == "source" {
                if source_notify || leaf_text(field)? != "Notify" {
                    return Err(EdtError::new(
                        "invalid adopted event subscription source state",
                    ));
                }
                source_notify = true;
                continue;
            }
            if shape.kind == "CommonForm" && name == "form" {
                if extended_form || leaf_text(field)? != "Extended" {
                    return Err(EdtError::new("invalid adopted common form state"));
                }
                extended_form = true;
                continue;
            }
            if shape.kind == "FunctionalOption" && name == "content" {
                if extended_content || leaf_text(field)? != "Extended" {
                    return Err(EdtError::new(
                        "invalid adopted functional option content state",
                    ));
                }
                extended_content = true;
                continue;
            }
            let checked = if name == "extendedConfigurationObject" {
                &mut binding_checked
            } else if shape.checked.is_some_and(|(edt, _)| name == edt) {
                &mut property_checked
            } else {
                return Err(EdtError::new(format!(
                    "unsupported adopted descriptor flag {name}"
                )));
            };
            if *checked || leaf_text(field)? != "Checked" {
                return Err(EdtError::new(format!(
                    "invalid adopted descriptor state for {name}"
                )));
            }
            *checked = true;
        }
        if !binding_checked
            || property_checked != (shape.checked.is_some() && !extended_content)
            || shape.kind == "CommonForm" && !extended_form
            || shape.kind == "Role" && !extended_blocks.contains("Rights")
            || shape.kind == "EventSubscription" && !source_notify
        {
            return Err(EdtError::new(
                "adopted descriptor is missing a checked property",
            ));
        }
        Ok((extended_content, extended_synonym, extended_blocks))
    }

    fn designer(&self, bytes: &[u8]) -> Result<Vec<u8>, EdtError> {
        let document = XmlReader::from_slice(bytes).map_err(EdtError::source)?;
        let root = document.root();
        let object = child(root, self.shape.kind)?
            .ok_or_else(|| EdtError::new("generated adopted descriptor is missing"))?;
        let properties = child(object, "Properties")?
            .ok_or_else(|| EdtError::new("generated adopted descriptor has no Properties"))?;
        if attribute(object, "uuid") != Some(self.own.to_string().as_str())
            || required_text(properties, "Name")? != self.name
            || child(properties, "ObjectBelonging")?.is_some()
            || child(properties, "ExtendedConfigurationObject")?.is_some()
        {
            return Err(EdtError::new(
                "generated adopted descriptor identity differs from EDT",
            ));
        }
        let mut sparse = properties.clone();
        let retained = if self.extended_content {
            Some("Content")
        } else if self.shape.kind == "DefinedType" {
            Some("Type")
        } else if self.shape.kind == "CommonForm" {
            Some("FormType")
        } else {
            self.shape.checked.map(|(_, xml)| xml)
        };
        for node in properties.children() {
            if let XmlNode::Element(field) = node
                && !matches!(field.name().raw(), "Name" | "Comment")
                && !(self.extended_synonym && field.name().raw() == "Synonym")
                && Some(field.name().raw()) != retained
            {
                sparse = remove_child(&sparse, field.name().raw());
            }
        }
        sparse = insert_before(&sparse, "Name", value("ObjectBelonging", "Adopted")?)?;
        let binding = value("ExtendedConfigurationObject", &self.base.to_string())?;
        if let Some(following) = retained {
            sparse = insert_before(&sparse, following, binding)?;
        } else {
            let mut nodes = sparse.children().to_vec();
            let indent = nodes.len().checked_sub(1)
                .filter(|index| matches!(&nodes[*index], XmlNode::Text(text) if text.value().trim().is_empty()))
                .ok_or_else(|| EdtError::new("missing generated descriptor indentation"))?;
            nodes.insert(indent, XmlNode::Element(binding));
            nodes.insert(indent, XmlNode::Text(ibcmd_xml::XmlText::new("\r\n\t\t\t")));
            sparse = sparse.with_children(nodes);
        }
        let mut object = replace_child(object, sparse);
        if let Some(values) = &self.enum_values {
            object = values.restore(&object)?;
        }
        let mut states: Vec<_> = known_blocks(self.shape.kind)
            .iter()
            .filter(|block| self.extended_blocks.contains(block.designer))
            .map(|block| (block.designer, "Extended"))
            .collect();
        if self.extended_content {
            states.push(("Content", "Extended"));
        } else if self.shape.kind == "CommonForm" {
            states.push(("Form", "Extended"));
        } else if self.shape.kind == "EventSubscription" {
            states.push(("Source", "Notify"));
        }
        let object = attach_states(root, object, &states)?;
        serialize(&document.with_root(replace_child(root, object)))
    }
}

fn attach_states(
    root: &XmlElement,
    object: XmlElement,
    states: &[(&str, &str)],
) -> Result<XmlElement, EdtError> {
    let current = child(&object, "InternalInfo")?;
    if states.is_empty() {
        if current.is_some() {
            return Ok(object);
        }
        let empty = XmlReader::from_slice(b"<InternalInfo/>").map_err(EdtError::source)?;
        return insert_before(&object, "Properties", empty.root().clone());
    }
    if namespace(&[root, &object], Some("xr")) != Some(XR)
        || current.is_some_and(|info| {
            info.children().iter().any(|node| {
            matches!(node, XmlNode::Element(field) if field.name().local() == "PropertyState")
        })
        })
    {
        return Err(EdtError::new(
            "unexpected generated adopted descriptor states",
        ));
    }
    let mut source = format!(r#"<InternalInfo xmlns:xr="{XR}">"#);
    for (property, state) in states {
        source.push_str(&format!("\r\n\t\t\t<xr:PropertyState>\r\n\t\t\t\t<xr:Property>{property}</xr:Property>\r\n\t\t\t\t<xr:State>{state}</xr:State>\r\n\t\t\t</xr:PropertyState>"));
    }
    source.push_str("\r\n\t\t</InternalInfo>");
    let appended = XmlReader::from_slice(source.as_bytes()).map_err(EdtError::source)?;
    let generated = appended.root();
    if let Some(info) = current {
        let mut nodes = info.children().to_vec();
        if matches!(nodes.last(), Some(XmlNode::Text(text)) if text.value().trim().is_empty()) {
            nodes.pop();
        }
        nodes.extend_from_slice(generated.children());
        Ok(replace_child(&object, info.with_children(nodes)))
    } else {
        let info =
            XmlElement::new(generated.name().clone()).with_children(generated.children().to_vec());
        insert_before(&object, "Properties", info)
    }
}
