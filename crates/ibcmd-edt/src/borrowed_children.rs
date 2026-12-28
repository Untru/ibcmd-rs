//! Project borrowed inline metadata using the ordinary structured codecs.
use crate::{
    EdtError,
    borrowed_descriptors::attach_states,
    borrowed_languages::{
        attribute, child, insert_before, leaf_text, namespace, remove_child, replace_child,
        require_unqualified_element, required_text, value,
    },
    borrowed_type, bounded,
};
use ibcmd_core::identity::ObjectUuid;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode, XmlReader, XmlText};
use std::collections::{BTreeMap, BTreeSet};

const EXTENSION: &str = "http://g5.1c.ru/v8/dt/metadata/mdclass/extension";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

#[derive(Default)]
pub(crate) struct Children(BTreeMap<ObjectUuid, AdoptedChild>);

struct AdoptedChild {
    base: Option<ObjectUuid>,
    name: String,
    kind: &'static str,
    synonym: bool,
    extended_module: bool,
    children: Children,
}

pub(crate) fn collection_kind(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "attributes" => "Attribute",
        "resources" => "Resource",
        "dimensions" => "Dimension",
        "tabularSections" => "TabularSection",
        "columns" => "Column",
        "commands" => "Command",
        _ => return None,
    })
}

fn binding_class(kind: &str) -> &str {
    match kind {
        "TabularSection" => "MdObjectExtension",
        "Column" => "ColumnExtension",
        "Command" => "BasicCommandExtension",
        _ => "BasicFeatureExtension",
    }
}

fn typed(kind: &str) -> bool {
    matches!(kind, "Attribute" | "Resource" | "Dimension")
}

impl Children {
    pub(crate) fn prepare(root: &XmlElement, owner: &str) -> Result<(XmlElement, Self), EdtError> {
        Self::prepare_level(root, &[root], owner)
    }

    fn prepare_level(
        parent: &XmlElement,
        frames: &[&XmlElement],
        owner: &str,
    ) -> Result<(XmlElement, Self), EdtError> {
        let mut result = Self::default();
        let mut bases = BTreeSet::new();
        let mut nodes = Vec::with_capacity(parent.children().len());
        for node in parent.children() {
            let XmlNode::Element(element) = node else {
                nodes.push(node.clone());
                continue;
            };
            let Some(kind) = collection_kind(element.name().raw()) else {
                nodes.push(node.clone());
                continue;
            };
            let controls = child(element, "extension")?;
            let belonging = child(element, "objectBelonging")?;
            let base = attribute(element, "extendedConfigurationObject");
            if belonging.is_none() && base.is_none() {
                let owned = if let Some(controls) = controls {
                    match kind {
                        "Command" => normalize_owned_command(frames, element, controls)?,
                        "Attribute"
                            if owner == "Document" && parent.name().raw() == "tabularSections" =>
                        {
                            normalize_owned_row_attribute(frames, element, controls)?
                        }
                        _ => {
                            return Err(EdtError::new(
                                "controls without a binding on an owned child",
                            ));
                        }
                    }
                } else {
                    element.clone()
                };
                nodes.push(XmlNode::Element(owned));
                continue;
            }
            require_unqualified_element(frames, element)?;
            let name = required_text(element, "name")?;
            bounded::component(&name)?;
            if name.trim().is_empty() || name.trim() != name {
                return Err(EdtError::new("invalid adopted child name"));
            }
            let (own, base, controls) =
                parse_optional_binding(frames, element, binding_class(kind))?;
            if let Some(base) = base
                && !bases.insert((kind, base))
            {
                return Err(EdtError::new("duplicate adopted child base identity"));
            }
            let mut ancestors = frames.to_vec();
            ancestors.push(element);
            let mut controls_scope = ancestors.clone();
            controls_scope.push(controls);
            let mut synonym = false;
            let mut checked_group = false;
            let mut parameter_type = false;
            let mut extended_module = false;
            for entry in controls.children() {
                let Some(field) = field(entry)? else { continue };
                require_unqualified_element(&controls_scope, field)?;
                match field.name().raw() {
                    "extendedConfigurationObject" => {}
                    "typeExtension" if typed(kind) => {}
                    "group"
                        if kind == "Command"
                            && !checked_group
                            && leaf_text(field)? == "Checked" =>
                    {
                        checked_group = true;
                    }
                    "commandParameterTypeExtension"
                        if kind == "Command" && !parameter_type && leaf_text(field)?.is_empty() =>
                    {
                        parameter_type = true;
                    }
                    "commandModule"
                        if kind == "Command"
                            && !extended_module
                            && leaf_text(field)? == "Extended" =>
                    {
                        extended_module = true;
                    }
                    "synonym" if !synonym && typed(kind) && leaf_text(field)? == "Extended" => {
                        synonym = true;
                    }
                    other => {
                        return Err(EdtError::new(format!(
                            "unsupported adopted {kind} flag {other}"
                        )));
                    }
                }
            }
            let mut generated = Vec::new();
            let mut found_synonym = false;
            for entry in element.children() {
                let Some(field) = field(entry)? else { continue };
                require_unqualified_element(&ancestors, field)?;
                match field.name().raw() {
                    "extension" | "objectBelonging" => continue,
                    "name" | "comment" => {}
                    "type" if typed(kind) => continue,
                    "group" if kind == "Command" && checked_group => {}
                    "synonym" if synonym => found_synonym = true,
                    "producedTypes" | "attributes" if kind == "TabularSection" => {}
                    other => {
                        return Err(EdtError::new(format!(
                            "unsupported adopted {kind} property {other}"
                        )));
                    }
                }
                generated.push(XmlNode::Element(field.clone()));
            }
            if synonym != found_synonym {
                return Err(EdtError::new("inconsistent adopted child synonym"));
            }
            if kind == "Command" {
                let group = required_text(element, "group")?;
                if !checked_group
                    || !parameter_type
                    || !crate::borrowed_descriptors::is_valid_command_group(&group)
                {
                    return Err(EdtError::new("unsupported adopted child command controls"));
                }
            }
            if typed(kind) {
                let type_extension = child(controls, "typeExtension")?
                    .ok_or_else(|| EdtError::new("adopted child is missing typeExtension"))?;
                let projected = borrowed_type::checked_type(element, controls, type_extension)?;
                generated.push(XmlNode::Element(projected));
                let mut undefined = vec!["minValue", "maxValue"];
                if frames.len() == 1 && !matches!(owner, "AccumulationRegister" | "DataProcessor") {
                    undefined.push("fillValue");
                }
                for tag in undefined {
                    let source = format!(
                        r#"<{tag} xmlns:core="http://g5.1c.ru/v8/dt/mcore" xmlns:xsi="{XSI}" xsi:type="core:UndefinedValue"/>"#
                    );
                    let parsed =
                        XmlReader::from_slice(source.as_bytes()).map_err(EdtError::source)?;
                    // The staged owner declares these namespaces for the ordinary codec.
                    let value = XmlElement::with_parts(
                        parsed.root().name().clone(),
                        parsed
                            .root()
                            .attributes()
                            .iter()
                            .filter(|attr| matches!(attr.kind(), AttributeKind::Ordinary(_)))
                            .cloned()
                            .collect(),
                        Vec::new(),
                    );
                    generated.push(XmlNode::Element(value));
                }
            }
            let attrs = element
                .attributes()
                .iter()
                .filter(|attr| match attr.kind() {
                    AttributeKind::Ordinary(name) => name.raw() != "extendedConfigurationObject",
                    AttributeKind::Namespace(_) => attr.value() != EXTENSION,
                })
                .cloned()
                .collect();
            let staged = XmlElement::with_parts(element.name().clone(), attrs, generated);
            let (staged, children) = if kind == "TabularSection" {
                Self::prepare_level(&staged, &ancestors, owner)?
            } else {
                (staged, Self::default())
            };
            if result
                .0
                .insert(
                    own,
                    AdoptedChild {
                        base,
                        name,
                        kind,
                        synonym,
                        extended_module,
                        children,
                    },
                )
                .is_some()
            {
                return Err(EdtError::new("duplicate adopted child identity"));
            }
            nodes.push(XmlNode::Element(staged));
        }
        Ok((parent.with_children(nodes), result))
    }

    pub(crate) fn command_modules(&self) -> impl Iterator<Item = (&str, bool)> {
        self.0
            .values()
            .filter(|item| item.kind == "Command")
            .map(|item| (item.name.as_str(), item.extended_module))
    }

    pub(crate) fn restore(
        &self,
        root: &XmlElement,
        parent: &XmlElement,
    ) -> Result<XmlElement, EdtError> {
        if self.0.is_empty() {
            return Ok(parent.clone());
        }
        let children = child(parent, "ChildObjects")?
            .ok_or_else(|| EdtError::new("generated owner is missing adopted children"))?;
        let mut checked = BTreeSet::new();
        let mut nodes = Vec::with_capacity(children.children().len());
        for node in children.children() {
            let adopted = if let XmlNode::Element(element) = node
                && let Some(uuid) =
                    attribute(element, "uuid").and_then(|uuid| ObjectUuid::parse(uuid).ok())
                && let Some(adopted) = self.0.get(&uuid)
            {
                if !checked.insert(uuid) {
                    return Err(EdtError::new("duplicate adopted child in generated XML"));
                }
                Some(XmlNode::Element(adopted.restore(root, element)?))
            } else {
                None
            };
            nodes.push(adopted.unwrap_or_else(|| node.clone()));
        }
        if checked.len() != self.0.len() {
            return Err(EdtError::new(
                "generated adopted child roster is incomplete",
            ));
        }
        Ok(replace_child(parent, children.with_children(nodes)))
    }
}

/// Native emits this empty roster for a borrowed register or tabular
/// section even when the extension adopts none of its children.
pub(crate) fn ensure_declared_child_objects(parent: XmlElement) -> Result<XmlElement, EdtError> {
    if child(&parent, "ChildObjects")?.is_some() {
        return Ok(parent);
    }
    let mut nodes = parent.children().to_vec();
    let empty = XmlReader::from_slice(b"<ChildObjects/>").map_err(EdtError::source)?;
    let marker = XmlNode::Element(empty.root().clone());
    if let Some(XmlNode::Text(text)) = nodes.last()
        && text.value().trim().is_empty()
        && let Some((_, indent)) = text.value().rsplit_once('\n')
    {
        let indent = XmlNode::Text(XmlText::new(format!("\r\n{indent}\t")));
        let before_close = nodes.len() - 1;
        nodes.splice(before_close..before_close, [indent, marker]);
    } else {
        nodes.push(marker);
    }
    Ok(parent.with_children(nodes))
}

impl AdoptedChild {
    fn restore(&self, root: &XmlElement, element: &XmlElement) -> Result<XmlElement, EdtError> {
        let properties = child(element, "Properties")?
            .ok_or_else(|| EdtError::new("generated adopted child lacks Properties"))?;
        if self.kind != element.name().raw() || self.name != required_text(properties, "Name")? {
            return Err(EdtError::new(
                "generated adopted child identity differs from EDT",
            ));
        }
        let mut retained = Vec::new();
        if self.synonym {
            retained.push("Synonym");
        }
        if typed(self.kind) {
            retained.push("Type");
        }
        if self.kind == "Command" {
            retained.extend(["Group", "CommandParameterType"]);
        }
        let sparse = adopted_properties(properties, self.base, &retained)?;
        let mut rebuilt = replace_child(element, sparse);
        if child(&rebuilt, "InternalInfo")?.is_none() {
            let empty = XmlReader::from_slice(b"<InternalInfo/>").map_err(EdtError::source)?;
            rebuilt = insert_before(&rebuilt, "Properties", empty.root().clone())?;
        }
        if self.extended_module {
            rebuilt = attach_states(root, rebuilt, &[("CommandModule", "Extended")])?;
        }
        let rebuilt = self.children.restore(root, &rebuilt)?;
        if self.kind == "TabularSection" {
            return ensure_declared_child_objects(rebuilt);
        }
        Ok(rebuilt)
    }
}

pub(crate) fn parse_binding<'a>(
    ancestors: &[&XmlElement],
    definition: &'a XmlElement,
    expected_class: &str,
) -> Result<(ObjectUuid, ObjectUuid, &'a XmlElement), EdtError> {
    let (own, base, controls) = parse_optional_binding(ancestors, definition, expected_class)?;
    let base =
        base.ok_or_else(|| EdtError::new("adopted object is missing its binding control"))?;
    Ok((own, base, controls))
}

pub(crate) fn parse_optional_binding<'a>(
    ancestors: &[&XmlElement],
    definition: &'a XmlElement,
    expected_class: &str,
) -> Result<(ObjectUuid, Option<ObjectUuid>, &'a XmlElement), EdtError> {
    let controls = child(definition, "extension")?
        .ok_or_else(|| EdtError::new("adopted object is missing its controls"))?;
    let mut ns = ancestors.to_vec();
    ns.extend([definition, controls]);
    let binding = child(controls, "extendedConfigurationObject")?;
    if let Some(control) = binding {
        require_unqualified_element(&ns, control)?;
        if leaf_text(control)? != "Checked" {
            return Err(EdtError::new("invalid adopted object binding control"));
        }
    } else if attribute(definition, "extendedConfigurationObject").is_some() {
        return Err(EdtError::new(
            "adopted object is missing its binding control",
        ));
    }
    if required_text(definition, "objectBelonging")? != "Adopted" {
        return Err(EdtError::new("invalid adopted object binding control"));
    }
    require_unqualified_element(&ns, controls)?;
    check_binding_class(&ns, controls, expected_class)?;
    let (own, base) = binding_uuids(definition, binding.is_some())?;
    Ok((own, base, controls))
}

pub(super) fn binding_uuids(
    definition: &XmlElement,
    has_base: bool,
) -> Result<(ObjectUuid, Option<ObjectUuid>), EdtError> {
    let uuid = |name| {
        let text = attribute(definition, name)
            .ok_or_else(|| EdtError::new(format!("adopted object is missing {name}")))?;
        ObjectUuid::parse(text).map_err(EdtError::source)
    };
    let own = uuid("uuid")?;
    let base = has_base
        .then(|| uuid("extendedConfigurationObject"))
        .transpose()?;
    if Some(own) == base {
        return Err(EdtError::new("self-referential adopted object binding"));
    }
    Ok((own, base))
}

pub(super) fn parse_owner_binding<'a>(
    ancestors: &[&XmlElement],
    definition: &'a XmlElement,
    expected_class: &str,
) -> Result<(ObjectUuid, Option<ObjectUuid>, &'a XmlElement), EdtError> {
    parse_optional_binding(ancestors, definition, expected_class)
}

pub(super) fn check_binding_class(
    ns: &[&XmlElement],
    controls: &XmlElement,
    expected_class: &str,
) -> Result<(), EdtError> {
    let mut attrs = controls
        .attributes()
        .iter()
        .filter_map(|attr| match attr.kind() {
            AttributeKind::Ordinary(name) => Some((name, attr.value())),
            _ => None,
        });
    let declared = attrs
        .next()
        .filter(|(name, _)| name.local() == "type" && namespace(ns, name.prefix()) == Some(XSI));
    if attrs.next().is_some()
        || !declared
            .and_then(|(_, type_)| type_.split_once(':'))
            .is_some_and(|(prefix, name)| {
                name == expected_class && namespace(ns, Some(prefix)) == Some(EXTENSION)
            })
    {
        return Err(EdtError::new(format!(
            "expected EDT adoption control {expected_class}"
        )));
    }
    Ok(())
}

// An extension-owned attribute inside an adopted row has no inherited
// synonym or choice form. The ordinary codec owns both local properties.
fn normalize_owned_row_attribute(
    frames: &[&XmlElement],
    element: &XmlElement,
    controls: &XmlElement,
) -> Result<XmlElement, EdtError> {
    let mut ns = frames.to_vec();
    ns.extend([element, controls]);
    require_unqualified_element(frames, element)?;
    require_unqualified_element(&ns, controls)?;
    check_binding_class(&ns, controls, "BasicFeatureExtension")?;
    let mut expected = BTreeSet::from(["synonym", "choiceForm"]);
    for node in controls.children() {
        let Some(flag) = field(node)? else { continue };
        require_unqualified_element(&ns, flag)?;
        if !expected.remove(flag.name().raw()) || leaf_text(flag)? != "Extended" {
            return Err(EdtError::new(
                "unsupported controls for an owned row attribute",
            ));
        }
    }
    if !expected.is_empty()
        || !element
            .children()
            .iter()
            .any(|node| matches!(node, XmlNode::Element(el) if el.name().raw() == "synonym"))
    {
        return Err(EdtError::new(
            "incomplete controls for an owned row attribute",
        ));
    }
    Ok(remove_child(element, "extension"))
}

fn normalize_owned_command(
    frames: &[&XmlElement],
    element: &XmlElement,
    controls: &XmlElement,
) -> Result<XmlElement, EdtError> {
    let mut ns = frames.to_vec();
    ns.extend([element, controls]);
    require_unqualified_element(frames, element)?;
    require_unqualified_element(&ns, controls)?;
    check_binding_class(&ns, controls, "BasicCommandExtension")?;
    let expected = [
        ("synonym", "Extended"),
        ("group", "Checked"),
        ("commandParameterType", "Checked"),
        ("picture", "Extended"),
    ];
    let mut found = BTreeSet::new();
    for node in controls.children() {
        let Some(flag) = field(node)? else { continue };
        require_unqualified_element(&ns, flag)?;
        if !expected.contains(&(flag.name().raw(), leaf_text(flag)?.as_str()))
            || !found.insert(flag.name().raw())
        {
            return Err(EdtError::new("unsupported controls for an owned command"));
        }
    }
    let properties: BTreeSet<_> = element
        .children()
        .iter()
        .filter_map(|node| match node {
            XmlNode::Element(property) => Some(property.name().raw()),
            _ => None,
        })
        .collect();
    if found.len() != expected.len() || !found.is_subset(&properties) {
        return Err(EdtError::new(
            "owned command controls do not match its local data",
        ));
    }
    let group = required_text(element, "group")?;
    let group_name = group.strip_prefix("CommandGroup.").unwrap_or("");
    if group_name.is_empty() || group_name.chars().any(|ch| ch == '.' || ch.is_whitespace()) {
        return Err(EdtError::new(
            "invalid command group reference on an owned command",
        ));
    }
    bounded::component(group_name)?;
    // A new command owns these properties. The EDT controls add no state
    // to the Designer descriptor when there is no inherited identity.
    Ok(remove_child(element, "extension"))
}

pub(crate) fn adopted_properties(
    properties: &XmlElement,
    base: impl Into<Option<ObjectUuid>>,
    retained: &[&str],
) -> Result<XmlElement, EdtError> {
    if child(properties, "ObjectBelonging")?.is_some()
        || child(properties, "ExtendedConfigurationObject")?.is_some()
    {
        return Err(EdtError::new(
            "generated properties already contain adoption data",
        ));
    }
    let mut sparse = properties.clone();
    for entry in properties.children() {
        if let XmlNode::Element(element) = entry {
            let name = element.name().raw();
            if !matches!(name, "Name" | "Comment") && !retained.contains(&name) {
                sparse = remove_child(&sparse, name);
            }
        }
    }
    for name in retained {
        if child(&sparse, name)?.is_none() {
            return Err(EdtError::new(format!(
                "generated adopted property {name} is missing"
            )));
        }
    }
    let sparse = insert_before(&sparse, "Name", value("ObjectBelonging", "Adopted")?)?;
    let Some(base) = base.into() else {
        return Ok(sparse);
    };
    let mut nodes = sparse.children().to_vec();
    let i = nodes
        .iter()
        .position(
            |node| matches!(node, XmlNode::Element(element) if element.name().raw() == "Comment"),
        )
        .ok_or_else(|| EdtError::new("generated adopted property Comment is missing"))?;
    if let Some(indent) = i.checked_sub(1).and_then(|i| nodes.get(i)).cloned() {
        if matches!(&indent, XmlNode::Text(text) if text.value().trim().is_empty()) {
            nodes.insert(i + 1, indent);
        } else {
            return Err(EdtError::new(
                "generated adopted property indentation is missing",
            ));
        }
    }
    nodes.insert(
        i + 2,
        XmlNode::Element(value("ExtendedConfigurationObject", &base.to_string())?),
    );
    Ok(sparse.with_children(nodes))
}

pub(crate) fn field(node: &XmlNode) -> Result<Option<&XmlElement>, EdtError> {
    match node {
        XmlNode::Element(element) => Ok(Some(element)),
        XmlNode::Text(text) if text.value().trim().is_empty() => Ok(None),
        _ => Err(EdtError::new("unexpected adopted metadata markup")),
    }
}
