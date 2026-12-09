//! An inherited form attribute remains in the main form's scope. EDT's XML
//! exporter omits direct bindings to it, and emits a zero for typed links.

use std::collections::{HashMap, HashSet};

use super::adopted_form_commands::{Control, controls, form, matching_control, rewrite, snapshot};
use super::adopted_form_data_paths::{attributes, data_path, field, has_native_type_prefixes};
use super::{attr, elements};
use crate::{
    AttributeKind, LexicalPolicy, XmlElement, XmlNode, XmlReader, XmlWriter, source_elements_equal,
};

type Attributes<'a> = Vec<(&'a str, i64, &'a XmlElement)>;

struct Scope<'a> {
    root: &'a XmlElement,
    controls: Vec<Control<'a>>,
    attributes: Attributes<'a>,
}

impl<'a> Scope<'a> {
    fn new(root: &'a XmlElement) -> Option<Self> {
        Some(Self {
            root,
            controls: controls(root)?,
            attributes: attributes(root)?,
        })
    }

    fn same(&self, control: &Control<'_>) -> Option<&Control<'a>> {
        matching_control(&self.controls, control)
    }

    fn same_item(&self, control: &Control<'_>) -> Option<&Control<'a>> {
        let &(kind, id, name) = control.path.last()?;
        if id <= 0 {
            return None;
        }
        let mut candidates = self.controls.iter().filter(|item| {
            item.path
                .last()
                .is_some_and(|&(_, other_id, other_name)| other_id == id || other_name == name)
        });
        let item = candidates.next()?;
        (candidates.next().is_none() && item.path.last() == Some(&(kind, id, name))).then_some(item)
    }
}

struct AdoptedForm<'a> {
    active: Scope<'a>,
    base: Scope<'a>,
    main: Scope<'a>,
}

impl AdoptedForm<'_> {
    fn main_attribute(&self, path: &str) -> Option<(&str, i64)> {
        let root = if let Some(path) = path.strip_prefix("Items.") {
            let (name, member) = path.split_once(".CurrentData.")?;
            if !symbolic_path(name) || !symbolic_path(member) {
                return None;
            }
            let table = self.main.controls.iter().find(|control| {
                control
                    .path
                    .last()
                    .is_some_and(|&(kind, _, candidate)| kind == "Table" && candidate == name)
            })?;
            let binding = data_path(self.main.same(table)?.node)??;
            for local in [&self.active, &self.base] {
                if data_path(local.same(table)?.node)?.is_some_and(|path| path != binding) {
                    return None;
                }
            }
            binding
        } else {
            path
        };
        if !symbolic_path(root) {
            return None;
        }
        let name = root.split('.').next()?;
        self.main.attributes.iter().find_map(|&(candidate, id, _)| {
            (candidate == name && id > 0).then_some((candidate, id))
        })
    }

    fn is_main_only_path(&self, path: &str) -> bool {
        let Some((name, id)) = self.main_attribute(path) else {
            return false;
        };
        self.active
            .attributes
            .iter()
            .chain(&self.base.attributes)
            .all(|&(candidate, local_id, _)| candidate != name && local_id != id)
    }

    fn unresolved_in_snapshot(&self, name: &str) -> bool {
        if name.contains('.') || !symbolic_path(name) {
            return false;
        }
        let Some((id, main)) = attribute_of(&self.main, name) else {
            return false;
        };
        let Some((active_id, active)) = attribute_of(&self.active, name) else {
            return false;
        };
        id > 0
            && active_id == id
            && self
                .base
                .attributes
                .iter()
                .all(|&(candidate, local_id, _)| candidate != name && local_id != id)
            && field(active, "Type")
                .flatten()
                .zip(field(main, "Type").flatten())
                .is_some_and(|(active, main)| source_elements_equal(active, main))
    }

    fn has_inherited_object_member(&self, path: &str) -> bool {
        let Some((name, member)) = path.split_once('.') else {
            return false;
        };
        // The catalog/document property provider treats their object reference
        // as a built-in read-only field. Its native symbolic binding survives.
        if !symbolic_path(path) || member.split('.').any(|part| part == "Ref") {
            return false;
        }
        let Some((_, id)) = self.main_attribute(path) else {
            return false;
        };
        let Some(main) = attribute_of(&self.main, name).and_then(|(_, node)| attribute_type(node))
        else {
            return false;
        };
        let owner = main
            .strip_prefix("cfg:CatalogObject.")
            .or_else(|| main.strip_prefix("cfg:DocumentObject."));
        if !owner.is_some_and(|owner| symbolic_path(owner) && !owner.contains('.')) {
            return false;
        }
        if self
            .base
            .attributes
            .iter()
            .any(|&(candidate, base_id, _)| candidate == name || base_id == id)
        {
            return false;
        }
        attribute_of(&self.active, name).is_some_and(|(active_id, active)| {
            active_id == id && attribute_type(active) == Some(main)
        })
    }

    fn is_locally_rebound(&self, path: &str) -> bool {
        let Some((name, id)) = self.main_attribute(path) else {
            return false;
        };
        let Some((active_id, active)) = attribute_of(&self.active, name) else {
            return false;
        };
        let Some((base_id, base)) = attribute_of(&self.base, name) else {
            return false;
        };
        if active_id <= 0 || active_id != base_id || active_id == id {
            return false;
        }
        let Some((_, main)) = attribute_of(&self.main, name) else {
            return false;
        };
        attribute_type(active).is_some_and(|kind| {
            attribute_type(base) == Some(kind) && attribute_type(main) == Some(kind)
        }) || (!path.contains('.')
            && qualified_string_type(active).is_some()
            && qualified_string_type(base)
                .zip(qualified_string_type(main))
                .is_some_and(|(base, main)| source_elements_equal(base, main)))
    }

    fn has_inherited_command(&self, name: &str, active_binding: bool) -> Option<bool> {
        let main = commands(self.main.root)?;
        let Some(&(_, main_id)) = main.iter().find(|&&(candidate, _)| candidate == name) else {
            return Some(false);
        };
        let base = commands(self.base.root)?;
        let active = commands(self.active.root)?;
        let find = |declarations: &[(&str, i64)]| {
            declarations
                .iter()
                .find_map(|&(candidate, id)| (candidate == name).then_some(id))
        };
        let active_id = find(&active);
        let base_id = find(&base);
        let conflicting_id = base
            .iter()
            .chain(&active)
            .any(|&(candidate, id)| candidate != name && id == main_id);
        if conflicting_id {
            return Some(false);
        }
        Some(match (base_id, active_id) {
            (None, None) => true,
            (None, Some(active_id)) => active_id == main_id,
            // A detached BaseForm can keep the symbolic name of the main
            // command even where the live form owns a separate declaration.
            (Some(base_id), Some(active_id)) if !active_binding => {
                active_id != main_id && (base_id == main_id || base_id == active_id)
            }
            _ => false,
        })
    }
}

fn symbolic_path(path: &str) -> bool {
    path.split('.').all(|part| {
        let mut characters = part.chars();
        characters
            .next()
            .is_some_and(|value| value == '_' || value.is_alphabetic())
            && characters.all(|value| value == '_' || value.is_alphanumeric())
    })
}

fn text(node: &XmlElement) -> Option<&str> {
    let [XmlNode::Text(value)] = node.children() else {
        return None;
    };
    Some(value.value())
}

fn attribute_of<'a>(scope: &Scope<'a>, name: &str) -> Option<(i64, &'a XmlElement)> {
    scope
        .attributes
        .iter()
        .find_map(|&(candidate, id, node)| (candidate == name).then_some((id, node)))
}

fn attribute_type(attribute: &XmlElement) -> Option<&str> {
    let types = field(attribute, "Type")??;
    let mut nodes = elements(types);
    let kind = nodes.next()?;
    (nodes.next().is_none() && kind.name().raw() == "v8:Type")
        .then(|| text(kind))
        .flatten()
}

fn qualified_string_type(attribute: &XmlElement) -> Option<&XmlElement> {
    let types = field(attribute, "Type")??;
    let mut nodes = elements(types);
    let kind = nodes.next()?;
    let qualifiers = nodes.next()?;
    let mut details = elements(qualifiers);
    let length = details.next()?;
    let allowed = details.next()?;
    (nodes.next().is_none()
        && details.next().is_none()
        && types.attributes().is_empty()
        && kind.name().raw() == "v8:Type"
        && kind.attributes().is_empty()
        && text(kind) == Some("xs:string")
        && qualifiers.name().raw() == "v8:StringQualifiers"
        && qualifiers.attributes().is_empty()
        && length.name().raw() == "v8:Length"
        && length.attributes().is_empty()
        && text(length).is_some_and(|value| value.parse::<u32>().is_ok())
        && allowed.name().raw() == "v8:AllowedLength"
        && allowed.attributes().is_empty()
        && matches!(text(allowed), Some("Variable" | "Fixed")))
    .then_some(types)
}

fn commands(root: &XmlElement) -> Option<Vec<(&str, i64)>> {
    let Some(declarations) = field(root, "Commands")? else {
        return Some(Vec::new());
    };
    let mut names = HashSet::new();
    let mut ids = HashSet::new();
    elements(declarations)
        .map(|command| {
            let name = attr(command, "name")?;
            let id = attr(command, "id")?.parse::<i64>().ok()?;
            (command.name().raw() == "Command" && id > 0 && names.insert(name) && ids.insert(id))
                .then_some((name, id))
        })
        .collect()
}

fn xr_field<'a>(node: &'a XmlElement, name: &str) -> Option<&'a XmlElement> {
    let mut children = elements(node).filter(|child| child.name().local() == name);
    let found = children.next()?;
    (found.name().prefix() == Some("xr") && children.next().is_none()).then_some(found)
}

fn allowed_link_prefixes(root: &XmlElement) -> bool {
    const PREFIXES: [(&str, &str); 3] = [
        ("xr", "http://v8.1c.ru/8.3/xcf/readable"),
        ("xs", "http://www.w3.org/2001/XMLSchema"),
        ("xsi", "http://www.w3.org/2001/XMLSchema-instance"),
    ];
    if !PREFIXES.iter().all(|&(prefix, uri)| {
        root.attributes().iter().any(|attribute| {
            matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if name == prefix)
                && attribute.value() == uri
        })
    }) {
        return false;
    }
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.attributes().iter().any(|attribute| {
            matches!(attribute.kind(), AttributeKind::Namespace(Some(name))
                if PREFIXES.iter().any(|&(prefix, uri)| name == prefix && attribute.value() != uri))
        }) {
            return false;
        }
        stack.extend(elements(node));
    }
    true
}

fn path_node(node: &XmlElement, choice: bool) -> Option<&XmlElement> {
    let field = xr_field(node, "DataPath")?;
    if choice {
        (field.attributes().len() == 1 && attr(field, "xsi:type") == Some("xs:string"))
            .then_some(field)
    } else {
        field.attributes().is_empty().then_some(field)
    }
}

struct Binding<'a> {
    name: &'a str,
    mode: &'a str,
    path: &'a XmlElement,
}

fn choice_links(node: &XmlElement) -> Option<Vec<Binding<'_>>> {
    let Some(links) = field(node, "ChoiceParameterLinks")? else {
        return Some(Vec::new());
    };
    let mut seen = HashSet::new();
    elements(links)
        .map(|link| {
            if link.name().raw() != "xr:Link" {
                return None;
            }
            let name = text(xr_field(link, "Name")?)?;
            let mode = text(xr_field(link, "ValueChange")?)?;
            seen.insert(name).then_some(Binding {
                name,
                mode,
                path: path_node(link, true)?,
            })
        })
        .collect()
}

fn type_link(node: &XmlElement) -> Option<Binding<'_>> {
    let link = field(node, "TypeLink")??;
    Some(Binding {
        name: "",
        mode: text(xr_field(link, "LinkItem")?)?,
        path: path_node(link, false)?,
    })
}

fn refreshed_choice_links<'a>(
    scope: &AdoptedForm<'_>,
    layouts: [(&'a XmlElement, &[Binding<'a>]); 3],
) -> Option<(&'a XmlElement, &'a XmlElement, Vec<XmlNode>)> {
    let [(saved, [old]), (active, [current]), (main, [latest])] = layouts else {
        return None;
    };
    let path = text(old.path)?;
    let filter_property = |name: &str| {
        name.strip_prefix("Filter.")
            .is_some_and(|name| !name.contains('.') && symbolic_path(name))
    };
    if old.name == latest.name
        || !filter_property(old.name)
        || !filter_property(latest.name)
        || current.name != latest.name
        || text(latest.path) != Some(path)
        || !scope.is_main_only_path(path)
    {
        return None;
    }
    let saved = field(saved, "ChoiceParameterLinks")??;
    let active = field(active, "ChoiceParameterLinks")??;
    let main = field(main, "ChoiceParameterLinks")??;
    if [saved, active, main]
        .iter()
        .any(|node| !node.attributes().is_empty())
        || !source_elements_equal(active, main)
    {
        return None;
    }
    // EDT refreshes this containment list as one feature. The old filter
    // key is the only permitted difference when the live form and main
    // independently agree on the whole list and its unreachable path.
    let old_name = xr_field(elements(saved).next()?, "Name")?;
    let renamed = rewrite(saved, &|node, children| {
        if std::ptr::eq(node, old_name) {
            *children = vec![XmlNode::text(latest.name)];
        }
    });
    if !source_elements_equal(&renamed, main) {
        return None;
    }
    let refreshed = rewrite(main, &|node, children| {
        if std::ptr::eq(node, latest.path) {
            *children = vec![XmlNode::text("0")];
        }
    });
    Some((saved, current.path, refreshed.children().to_vec()))
}

fn clear_inherited_links(
    scope: &AdoptedForm<'_>,
    binding: &Binding<'_>,
    active: &[Binding<'_>],
    main: &[Binding<'_>],
    zero: &mut HashSet<*const XmlElement>,
) {
    let Some(path) = text(binding.path) else {
        return;
    };
    let matching = |link: &&Binding<'_>| link.name == binding.name;
    let Some(main) = main.iter().find(matching) else {
        return;
    };
    let Some(main_path) = text(main.path) else {
        return;
    };
    if main.mode != binding.mode {
        return;
    }
    let own = active.iter().find(matching);
    if path == main_path && scope.unresolved_in_snapshot(path) {
        if own.is_some_and(|own| text(own.path) == Some(path) && own.mode == binding.mode) {
            zero.insert(binding.path);
        }
        return;
    }
    if !scope.is_main_only_path(path)
        || !scope.is_main_only_path(main_path)
        || own.is_some_and(|own| own.mode != binding.mode || text(own.path) != Some(main_path))
    {
        return;
    }
    // The detached snapshot can link to a scalar form attribute while the
    // live link references a member of the main data processor attribute.
    // Both links must be unreachable independently. An authored live path
    // to a different object is kept even if its last member has the same name.
    if path != main_path {
        let Some((owner, member)) = main_path.split_once('.') else {
            return;
        };
        let is_main_object = attribute_of(&scope.main, owner)
            .and_then(|(_, node)| attribute_type(node))
            .is_some_and(|kind| kind.starts_with("cfg:DataProcessorObject."));
        let is_detached_scalar = attribute_of(&scope.main, path)
            .and_then(|(_, node)| attribute_type(node))
            .is_some_and(|kind| kind.starts_with("xs:"));
        if own.is_none()
            || member != path
            || binding.name.strip_prefix("Filter.") != Some(path)
            || !is_main_object
            || !is_detached_scalar
        {
            return;
        }
    }
    if let Some(own) = own {
        zero.insert(own.path);
    }
    zero.insert(binding.path);
}

fn clear_inherited_command(
    scope: &AdoptedForm<'_>,
    base: &XmlElement,
    active: &XmlElement,
    main: &XmlElement,
    zero: &mut HashSet<*const XmlElement>,
) -> Option<()> {
    fn button_type(button: &XmlElement) -> Option<Option<&str>> {
        Some(match field(button, "Type")? {
            Some(kind) => Some(text(kind)?),
            None => None,
        })
    }
    let base_type = button_type(base)?;
    if button_type(active)? != base_type || button_type(main)? != base_type {
        return None;
    }
    let base = field(base, "CommandName")??;
    let command = text(base)?;
    if text(field(main, "CommandName")??) != Some(command) {
        return None;
    }
    let active = field(active, "CommandName")?;
    if active.is_some_and(|field| text(field) != Some(command)) {
        return None;
    }
    let inherited = if let Some(name) = command.strip_prefix("Form.Command.") {
        symbolic_path(name)
            && !name.contains('.')
            && scope.has_inherited_command(name, active.is_some())?
    } else {
        let mut target = command.split('.');
        let basic_command = matches!(target.next(), Some("Catalog" | "DataProcessor"))
            && target.next().is_some()
            && target.next() == Some("Command")
            && target.next().is_some()
            && target.next().is_none()
            && symbolic_path(command);
        basic_command
            || command
                .strip_prefix("CommonCommand.")
                .is_some_and(|name| !name.contains('.') && symbolic_path(name))
    };
    if inherited {
        zero.insert(base);
        if let Some(active) = active {
            zero.insert(active);
        }
    }
    Some(())
}

/// Project a binding that resolves through the main form and has the same
/// layout identity in all three layers. The caller supplies the main form
/// reached by the adopted UUID, and never a separately supplied CFE.
pub fn project_inherited_form_bindings(expected: &[u8], inherited: &[u8]) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let inherited = XmlReader::from_slice(inherited).ok()?;
    let active = expected.root();
    let main = inherited.root();
    if !form(active) || !form(main) {
        return None;
    }
    let base = snapshot(active)??;
    let scope = AdoptedForm {
        active: Scope::new(active)?,
        base: Scope::new(base)?,
        main: Scope::new(main)?,
    };
    let project_links = allowed_link_prefixes(active) && allowed_link_prefixes(main);
    let project_typed = has_native_type_prefixes(active) && has_native_type_prefixes(main);
    let mut omit: HashSet<*const XmlElement> = HashSet::new();
    let mut zero = HashSet::new();
    let mut restore_data = HashMap::new();
    let mut restore_rows = HashMap::new();
    let mut refresh_links = HashMap::new();
    for control in &scope.base.controls {
        let Some(active) = scope.active.same(control).map(|item| item.node) else {
            continue;
        };
        if scope.base.same(control).is_none() {
            continue;
        }
        let Some(main) = scope.main.same(control).map(|item| item.node) else {
            let Some(main_item) = scope.main.same_item(control) else {
                continue;
            };
            if control.node.name().raw() == "Button"
                && matches!(field(active, "CommandName"), Some(None))
                && field(control.node, "CommandName")
                    .flatten()
                    .and_then(text)
                    .is_some_and(|binding| binding.starts_with("Form.Command."))
            {
                clear_inherited_command(&scope, control.node, active, main_item.node, &mut zero);
            }
            // A retained field can move with its containing group. EDT
            // resolves the typed member through the form attribute, not the
            // layout ancestors. Both extension layers still identify the
            // same item and the live main form must agree on its binding.
            if project_typed
                && let Some(Some(path)) = data_path(active)
                && data_path(control.node) == Some(None)
                && scope.has_inherited_object_member(path)
                && data_path(main_item.node) == Some(Some(path))
            {
                omit.insert(field(active, "DataPath")?? as *const XmlElement);
            }
            continue;
        };
        if let Some(Some(path)) = data_path(active)
            && data_path(control.node) == Some(None)
            && data_path(main) == Some(Some(path))
        {
            if scope.is_main_only_path(path)
                || (project_typed && scope.has_inherited_object_member(path))
            {
                omit.insert(field(active, "DataPath")?? as *const XmlElement);
            } else if project_typed && scope.is_locally_rebound(path) {
                // The auto-adopted-feature synchronizer also copies the main
                // binding into a detached BaseForm when the local declaration
                // rebinds the main attribute in both extension layouts.
                restore_data.insert(control.node as *const XmlElement, (active, main));
            }
        }
        if let Some(Some(path)) = data_path(control.node)
            && data_path(active) == Some(Some(path))
            && data_path(main) == Some(Some(path))
            && scope.unresolved_in_snapshot(path)
        {
            omit.insert(field(control.node, "DataPath")?? as *const XmlElement);
        }
        if control.node.name().raw() == "Table"
            && project_typed
            && let Some(Some(binding)) = data_path(active)
            && scope.is_locally_rebound(binding)
            && data_path(main) == Some(Some(binding))
            && let Some(picture) = field(active, "RowPictureDataPath").flatten().and_then(text)
            && field(main, "RowPictureDataPath").flatten().and_then(text) == Some(picture)
            && matches!(field(control.node, "RowPictureDataPath"), Some(None))
            && picture.split_once('.').is_some_and(|(owner, member)| {
                owner == binding && symbolic_path(member) && !member.contains('.')
            })
        {
            // The table can need both fields. Keep RowPictureDataPath in a
            // separate map entry keyed by its original field value's owner.
            restore_rows.insert(control.node as *const XmlElement, (active, main));
        }
        if matches!(control.node.name().raw(), "Page" | "UsualGroup")
            && let Some(main_path) = field(main, "TitleDataPath").flatten().and_then(text)
        {
            let inherited_attribute = if let Ok(id) = main_path.parse::<i64>() {
                scope
                    .main
                    .attributes
                    .iter()
                    .find_map(|&(name, candidate, _)| (id == candidate && id > 0).then_some(name))
            } else {
                symbolic_path(main_path).then_some(main_path)
            };
            if let Some(attribute) = inherited_attribute
                && !attribute.contains('.')
                && scope.is_main_only_path(attribute)
            {
                for current in [active, control.node] {
                    if let Some(candidate) = field(current, "TitleDataPath").flatten()
                        && text(candidate) == Some(main_path)
                    {
                        omit.insert(candidate as *const XmlElement);
                    }
                }
            }
        }
        if control.node.name().raw() == "InputField"
            && data_path(active) == Some(None)
            && data_path(control.node) == Some(None)
            && data_path(main).is_some_and(|path| path.is_some())
            && let Some(main_choice) = field(main, "ChoiceForm").flatten().and_then(text)
            && symbolic_path(main_choice)
        {
            // An inherited choice form on an unbound input cannot resolve
            // through the field's local data item in the extension model.
            for current in [active, control.node] {
                if let Some(candidate) = field(current, "ChoiceForm").flatten()
                    && text(candidate) == Some(main_choice)
                {
                    omit.insert(candidate as *const XmlElement);
                }
            }
        }
        if control.node.name().raw() == "Button" {
            clear_inherited_command(&scope, control.node, active, main, &mut zero);
        }
        if !project_links || control.node.name().raw() != "InputField" {
            continue;
        }
        if let (Some(saved_links), Some(active_links), Some(main_links)) = (
            choice_links(control.node),
            choice_links(active),
            choice_links(main),
        ) {
            if let Some((saved, active_path, replacement)) = refreshed_choice_links(
                &scope,
                [
                    (control.node, &saved_links),
                    (active, &active_links),
                    (main, &main_links),
                ],
            ) {
                refresh_links.insert(saved as *const XmlElement, replacement);
                zero.insert(active_path);
            } else {
                for binding in &saved_links {
                    clear_inherited_links(&scope, binding, &active_links, &main_links, &mut zero);
                }
            }
        }
        if let (Some(base), Some(main)) = (type_link(control.node), type_link(main)) {
            let active = match field(active, "TypeLink") {
                Some(None) => None,
                Some(Some(_)) => match type_link(active) {
                    Some(link) => Some(link),
                    None => continue,
                },
                None => continue,
            };
            clear_inherited_links(&scope, &base, active.as_slice(), &[main], &mut zero);
        }
    }
    if zero.is_empty() && omit.is_empty() && restore_data.is_empty() && restore_rows.is_empty() {
        return None;
    }
    let root = rewrite(expected.root(), &|node, children| {
        if let Some(replacement) = refresh_links.get(&(node as *const XmlElement)) {
            children.clone_from(replacement);
            return;
        }
        if zero.contains(&(node as *const XmlElement)) {
            *children = vec![XmlNode::text("0")];
            return;
        }
        let mut index = 0;
        children.retain(|_| {
            let child = &node.children()[index];
            index += 1;
            !matches!(child, XmlNode::Element(element) if omit.contains(&(element as *const XmlElement)))
        });
        if let Some(&(active, main)) = restore_data.get(&(node as *const XmlElement)) {
            restore_field(children, active, main, "DataPath");
        }
        if let Some(&(active, main)) = restore_rows.get(&(node as *const XmlElement)) {
            restore_field(children, active, main, "RowPictureDataPath");
        }
    });
    XmlWriter::to_vec(&expected.with_root(root), LexicalPolicy::Preserve).ok()
}

fn restore_field(children: &mut Vec<XmlNode>, active: &XmlElement, main: &XmlElement, name: &str) {
    let (Some(Some(replacement)), Some(Some(anchor))) = (field(active, name), field(main, name))
    else {
        return;
    };
    let Some(main_index) = main.children().iter().position(
        |child| matches!(child, XmlNode::Element(element) if std::ptr::eq(element, anchor)),
    ) else {
        return;
    };
    // The main layout can still place a command ahead of the binding when
    // the active extension only carries the binding itself.
    let index = main.children()[..main_index]
        .iter()
        .rev()
        .find_map(|old| {
            match old {
            XmlNode::Element(old) => children.iter().position(|child| {
                matches!(child, XmlNode::Element(element) if element.name() == old.name())
            }).map(|position| position + 1),
            _ => None,
        }
        })
        .unwrap_or(0);
    children.insert(index, XmlNode::Element(replacement.clone()));
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMESPACES: &str = r#"xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#;

    fn attribute(name: &str, id: i64, kind: &str) -> String {
        format!(
            r#"<Attributes><Attribute name="{name}" id="{id}"><Type><v8:Type>{kind}</v8:Type></Type></Attribute></Attributes>"#
        )
    }

    fn link(name: &str, path: &str) -> String {
        format!(
            r#"<xr:Link><xr:Name>{name}</xr:Name><xr:DataPath xsi:type="xs:string">{path}</xr:DataPath><xr:ValueChange>Clear</xr:ValueChange></xr:Link>"#
        )
    }

    fn field_with(path: &str, parameter_links: &str) -> String {
        format!(
            r#"<ChildItems><InputField name="Filter" id="7">{path}{parameter_links}</InputField></ChildItems>"#
        )
    }

    fn root(active: &str, base: &str) -> String {
        format!(
            r#"<Form {NAMESPACES} xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" version="2.20">{active}{base}</Form>"#
        )
    }

    fn snapshot_of(children: &str) -> String {
        format!("<BaseForm>{children}</BaseForm>")
    }

    #[test]
    fn omits_unreachable_borrowed_title_and_choice_bindings() {
        let title = "<TitleDataPath>4</TitleDataPath>";
        let choice = "<ChoiceForm>Catalog.Probe.Form.ChoiceForm</ChoiceForm>";
        let controls = |path: &str| {
            format!(
                r#"<ChildItems><Pages name="Pages" id="10"><ChildItems><Page name="Details" id="11">{title}</Page></ChildItems></Pages><InputField name="Filter" id="12">{path}{choice}</InputField></ChildItems>"#
            )
        };
        let local = controls("");
        let declared = r#"<Attributes><Attribute name="Caption" id="4"/></Attributes>"#;
        let main = root(
            &format!("{declared}{}", controls("<DataPath>Caption</DataPath>")),
            "",
        );
        let source = root(&local, &snapshot_of(&local));
        let inherited =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let expected = source.replace(title, "").replace(choice, "");
        assert!(crate::equal_ignoring_source_formatting(
            &inherited,
            expected.as_bytes()
        ));

        let bound = controls("<DataPath>Caption</DataPath>");
        let own = root(&format!("{declared}{bound}"), &snapshot_of(&bound));
        assert!(project_inherited_form_bindings(own.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn inherited_direct_paths_are_omitted_and_typed_links_write_zero() {
        let direct = "<DataPath>Object.Items</DataPath>";
        let type_link = "<TypeLink><xr:DataPath>Object.Location</xr:DataPath><xr:LinkItem>2</xr:LinkItem></TypeLink>";
        let links = format!(
            "<ChoiceParameterLinks>{}{}</ChoiceParameterLinks>{type_link}",
            link("Filter.Products", "Object.Products"),
            link("Filter.Local", "Local"),
        );
        let layout = field_with(direct, &links);
        let inherited_layout = field_with("", &links);
        let local_attribute = attribute("Local", 20, "xs:string");
        let source = root(
            &format!("{layout}{local_attribute}"),
            &snapshot_of(&inherited_layout),
        );
        let main = root(
            &format!(
                "{layout}{}",
                attribute("Object", 1, "cfg:DocumentObject.Sample")
            ),
            "",
        );
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let projected = String::from_utf8(projected).unwrap();
        assert!(!projected.contains(direct));
        assert_eq!(
            projected
                .matches(r#"<xr:DataPath xsi:type="xs:string">0"#)
                .count(),
            2
        );
        assert_eq!(
            projected
                .matches("<xr:DataPath>0</xr:DataPath><xr:LinkItem>2")
                .count(),
            2
        );
        assert_eq!(projected.matches(">Local</xr:DataPath>").count(), 2);
    }

    #[test]
    fn changed_or_locally_declared_links_keep_their_binding() {
        let links = |path| {
            format!(
                "<ChoiceParameterLinks>{}</ChoiceParameterLinks>",
                link("Filter.Products", path)
            )
        };
        let source_layout = field_with("", &links("Object.OtherProducts"));
        let inherited_layout = field_with("", &links("Object.Products"));
        let source = root(&source_layout, &snapshot_of(&inherited_layout));
        let main = root(
            &format!(
                "{inherited_layout}{}",
                attribute("Object", 1, "cfg:DocumentObject.Sample")
            ),
            "",
        );
        assert!(project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).is_none());

        let source = root(
            &format!(
                "{inherited_layout}{}",
                attribute("Object", 30, "cfg:DocumentObject.Sample")
            ),
            &snapshot_of(&inherited_layout),
        );
        assert!(project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).is_none());

        let source = root(&inherited_layout, &snapshot_of(&inherited_layout)).replace(
            "<xr:Link>",
            r#"<xr:Link xmlns:xr="http://example.com/foreign">"#,
        );
        assert!(project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn refreshes_only_the_saved_filter_key_and_serializes_unreachable_links_as_zero() {
        let links = |name: &str, path: &str| {
            format!(
                "<ChoiceParameterLinks>{}</ChoiceParameterLinks>",
                link(name, path)
            )
            .replace(">Clear<", ">DontChange<")
        };
        let path = "BusinessTransaction";
        let current_name = "Filter.BusinessOperation";
        let current = field_with("", &links(current_name, path));
        let snapshot = field_with("", &links("Filter.Currency", path));
        let main = root(
            &format!(
                "{current}{}",
                attribute(path, 51, "cfg:EnumRef.BusinessTransactions")
            ),
            "",
        );
        let source = root(&current, &snapshot_of(&snapshot));
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let refreshed = field_with("", &links(current_name, "0"));
        let expected = root(&refreshed, &snapshot_of(&refreshed));
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));

        for edited in [
            current.replace(current_name, "Filter.Authored"),
            current.replace(path, "AnotherAttribute"),
            current.replace("DontChange", "Clear"),
            current.replace(
                "</ChoiceParameterLinks>",
                &format!("{}</ChoiceParameterLinks>", link("Filter.Additional", path)),
            ),
        ] {
            let changed = root(&edited, &snapshot_of(&snapshot));
            assert!(project_inherited_form_bindings(changed.as_bytes(), main.as_bytes()).is_none());
        }
        let edited_snapshot = snapshot.replace("DontChange", "Clear");
        let changed = root(&current, &snapshot_of(&edited_snapshot));
        assert!(project_inherited_form_bindings(changed.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn inherited_command_targets_write_zero_only_when_unmodified() {
        let local = "Form.Command.Outside";
        let common = "CommonCommand.Create";
        let buttons = |local_binding| {
            format!(
                r#"<ChildItems><Button name="Local" id="7"><CommandName>{local_binding}</CommandName></Button><Button name="Common" id="8"><CommandName>{common}</CommandName></Button></ChildItems>"#
            )
        };
        let unmodified = buttons(local);
        let main = root(
            &format!(r#"{unmodified}<Commands><Command name="Outside" id="2"/></Commands>"#),
            "",
        );
        let source = root(&unmodified, &snapshot_of(&unmodified));
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let output = String::from_utf8(projected).unwrap();
        assert_eq!(output.matches("<CommandName>0</CommandName>").count(), 4);

        let changed = buttons("Form.Command.Inside");
        let source = root(&changed, &snapshot_of(&unmodified));
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let output = String::from_utf8(projected).unwrap();
        assert_eq!(output.matches("<CommandName>0</CommandName>").count(), 2);
        assert!(output.contains("Form.Command.Outside"));
        assert!(output.contains("Form.Command.Inside"));
    }

    #[test]
    fn imported_command_references_keep_declarations_and_follow_their_form_scope() {
        let controls = r#"<ChildItems><Button name="Print" id="7"><CommandName>Form.Command.Print</CommandName></Button><Button name="Related" id="8"><CommandName>Catalog.Example.Command.ShowRelated</CommandName></Button></ChildItems>"#;
        let declared = |id| format!(r#"<Commands><Command name="Print" id="{id}"/></Commands>"#);
        let main = root(&format!("{controls}{}", declared(1)), "");
        let source = root(
            &format!("{controls}{}", declared(1)),
            &snapshot_of(controls),
        );
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let output = String::from_utf8(projected).unwrap();
        assert_eq!(output.matches("<CommandName>0</CommandName>").count(), 4);
        assert!(output.contains(r#"<Command name="Print" id="1"/>"#));

        let detached = controls.replace("<CommandName>Form.Command.Print</CommandName>", "");
        let source = root(
            &format!("{detached}{}", declared(5)),
            &snapshot_of(&format!("{controls}{}", declared(5))),
        );
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let output = String::from_utf8(projected).unwrap();
        assert_eq!(output.matches("<CommandName>0</CommandName>").count(), 3);
        assert_eq!(
            output.matches(r#"<Command name="Print" id="5"/>"#).count(),
            2
        );

        let explicit = root(
            &format!("{controls}{}", declared(5)),
            &snapshot_of(&format!("{controls}{}", declared(5))),
        );
        let projected =
            project_inherited_form_bindings(explicit.as_bytes(), main.as_bytes()).unwrap();
        let output = String::from_utf8(projected).unwrap();
        assert_eq!(output.matches("<CommandName>0</CommandName>").count(), 2);
        assert_eq!(
            output
                .matches("<CommandName>Form.Command.Print</CommandName>")
                .count(),
            2
        );
    }

    #[test]
    fn inherited_metadata_member_is_omitted_while_object_reference_survives() {
        let controls = r#"<ChildItems><InputField name="Description" id="7"><DataPath>Value.Description</DataPath></InputField><Button name="Related" id="8"><DataPath>Value.Ref</DataPath></Button></ChildItems>"#;
        let attributes = attribute("Value", 1, "cfg:CatalogObject.Sample");
        let active = format!("{controls}{attributes}");
        let snapshot = controls
            .replace("<DataPath>Value.Description</DataPath>", "")
            .replace("<DataPath>Value.Ref</DataPath>", "");
        let source = root(&active, &snapshot_of(&snapshot));
        let main = root(&active, "");
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let output = String::from_utf8(projected).unwrap();
        assert!(!output.contains("Value.Description"));
        assert!(output.contains("Value.Ref"));

        let local = active.replace("cfg:CatalogObject.Sample", "cfg:ValueTable");
        let source = root(&local, &snapshot_of(&snapshot));
        assert!(project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn moved_field_keeps_the_identity_of_its_inherited_object_member() {
        let controls = |members| {
            format!(
                r#"<ChildItems><InputField name="Description" id="7">{members}</InputField></ChildItems>"#
            )
        };
        let group = |controls, id| {
            format!(
                r#"<ChildItems><UsualGroup name="Group" id="{id}">{controls}</UsualGroup></ChildItems>"#
            )
        };
        let binding = "<DataPath>Value.Description</DataPath>";
        let declaration = attribute("Value", 1, "cfg:CatalogObject.Sample");
        let detached = group(controls(""), 5);
        let active = group(controls(binding), 5);
        let source = root(&format!("{active}{declaration}"), &snapshot_of(&detached));
        let main = root(&format!("{}{declaration}", controls(binding)), "");
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            source.replace(binding, "").as_bytes()
        ));

        for changed_main in [
            main.replace("Value.Description", "Value.Other"),
            main.replace(r#"id="7""#, r#"id="8""#),
            main.replace(
                "</ChildItems>",
                r#"<InputField name="Other" id="7"/></ChildItems>"#,
            ),
        ] {
            assert!(
                project_inherited_form_bindings(source.as_bytes(), changed_main.as_bytes())
                    .is_none()
            );
        }
    }

    #[test]
    fn refreshed_page_ancestors_enable_only_proven_inherited_bindings() {
        let contents = |path: &str, command: &str| {
            format!(
                r#"<ChildItems><InputField name="Code" id="12">{path}</InputField><Button name="Fill" id="13">{command}</Button></ChildItems>"#
            )
        };
        let controls = |kind: &str, contents: &str| {
            format!(r#"<ChildItems><{kind} name="Codes" id="7">{contents}</{kind}></ChildItems>"#)
        };
        let type_declaration = attribute("Object", 1, "cfg:CatalogObject.Sample");
        let command_declaration = r#"<Commands><Command name="Fill" id="5"/></Commands>"#;
        let path = "<DataPath>Object.Code</DataPath>";
        let command = "<CommandName>Form.Command.Fill</CommandName>";
        let canonical = contents(path, command);
        let main_controls = controls("UsualGroup", &canonical);
        let main = root(
            &format!("{main_controls}{type_declaration}{command_declaration}"),
            "",
        );
        let wrap = |controls: &str| {
            format!(
                r#"<ChildItems><UsualGroup name="CodesWrapper" id="6">{controls}</UsualGroup></ChildItems>"#
            )
        };
        let saved = wrap(&controls("Page", &contents("", command)));
        let active = wrap(&controls("UsualGroup", &contents(path, "")));
        let own = root(
            &format!("{active}{type_declaration}"),
            &format!(r#"<BaseForm version="2.20">{saved}</BaseForm>"#),
        );
        assert!(project_inherited_form_bindings(own.as_bytes(), main.as_bytes()).is_none());
        let output =
            super::super::project_adopted_form_inheritance(own.as_bytes(), main.as_bytes(), true)
                .unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(!output.contains(path));
        assert!(!output.contains(command));
        assert_eq!(output.matches("<CommandName>0</CommandName>").count(), 1);

        let new_path = own.replace("Object.Code", "Object.ChangedCode");
        let output = super::super::project_adopted_form_inheritance(
            new_path.as_bytes(),
            main.as_bytes(),
            true,
        )
        .unwrap();
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("<DataPath>Object.ChangedCode</DataPath>")
        );
    }

    #[test]
    fn moved_button_zeros_only_its_unresolved_snapshot_command() {
        let inherited = r#"<ChildItems><Button name="Print" id="7"><CommandName>Form.Command.Print</CommandName></Button></ChildItems>"#;
        let own = inherited.replace("<CommandName>Form.Command.Print</CommandName>", "");
        let group = |body: &str| {
            format!(
                r#"<ChildItems><ButtonGroup name="Tools" id="10">{body}</ButtonGroup></ChildItems>"#
            )
        };
        let source = root(&group(&own), &snapshot_of(&group(inherited)));
        let main = root(
            &format!(r#"{inherited}<Commands><Command name="Print" id="8"/></Commands>"#),
            "",
        );
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            source.replace("Form.Command.Print", "0").as_bytes()
        ));

        let changed = root(
            &group(&inherited.replace("Form.Command.Print", "Form.Command.Own")),
            &snapshot_of(&group(inherited)),
        );
        assert!(project_inherited_form_bindings(changed.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn rebound_string_with_unchanged_snapshot_qualifiers_restores_its_path() {
        let binding = "<DataPath>Status</DataPath>";
        let scalar = |id, length| {
            format!(
                r#"<Attributes><Attribute name="Status" id="{id}"><Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers><v8:Length>{length}</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type></Attribute></Attributes>"#
            )
        };
        let active = format!("{}{}", field_with(binding, ""), scalar(20, 15));
        let base = format!("{}{}", field_with("", ""), scalar(20, 12));
        let main = root(&format!("{}{}", field_with(binding, ""), scalar(2, 12)), "");
        let source = root(&active, &snapshot_of(&base));
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let expected = root(
            &active,
            &snapshot_of(&format!("{}{}", field_with(binding, ""), scalar(20, 12))),
        );
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));
        let changed_main = main.replace(">12<", ">13<");
        assert!(
            project_inherited_form_bindings(source.as_bytes(), changed_main.as_bytes()).is_none()
        );
    }

    #[test]
    fn inherited_attribute_keeps_live_bindings_when_absent_from_the_snapshot() {
        let path = "<DataPath>Warehouse</DataPath>";
        let links = format!(
            "<ChoiceParameterLinks>{}</ChoiceParameterLinks>",
            link("Filter.Owner", "Warehouse")
        );
        let layout = field_with(path, &links);
        let declaration = attribute("Warehouse", 6, "cfg:CatalogRef.Warehouses");
        let active = format!("{layout}{declaration}");
        let main = root(&active, "");
        let source = root(&active, &snapshot_of(&layout));
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let expected_snapshot = field_with("", &links.replace(">Warehouse<", ">0<"));
        let expected = root(&active, &snapshot_of(&expected_snapshot));
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));

        let base_local = root(&active, &snapshot_of(&active));
        assert!(project_inherited_form_bindings(base_local.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn inherited_link_clears_both_unreachable_forms_of_the_same_member() {
        let layout = |path| {
            field_with(
                "",
                &format!(
                    "<ChoiceParameterLinks>{}</ChoiceParameterLinks>",
                    link("Filter.Approved", path),
                ),
            )
        };
        let active = layout("Request.Approved");
        let detached = layout("Approved");
        let declarations = [
            attribute("Request", 1, "cfg:DataProcessorObject.Request"),
            attribute("Approved", 2, "xs:boolean"),
            attribute("OtherRequest", 3, "cfg:DataProcessorObject.OtherRequest"),
        ]
        .concat()
        .replace("</Attributes><Attributes>", "");
        let main = root(&format!("{active}{declarations}"), "");
        let source = root(&active, &snapshot_of(&detached));
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let normalized = layout("0");
        let expected = root(&normalized, &snapshot_of(&normalized));
        assert!(crate::equal_ignoring_source_formatting(
            &projected,
            expected.as_bytes()
        ));

        let override_source = root(&layout("OtherRequest.Approved"), &snapshot_of(&detached));
        assert!(
            project_inherited_form_bindings(override_source.as_bytes(), main.as_bytes()).is_none()
        );

        let local = format!("{active}{}", attribute("Approved", 20, "xs:boolean"));
        let source = root(&local, &snapshot_of(&detached));
        assert!(project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn a_rebinding_in_both_layouts_restores_the_base_table_and_its_row_picture() {
        let layout = r#"<ChildItems><Table name="Results" id="7"><FileDragMode>AsFile</FileDragMode><DataPath>List</DataPath><RowPictureDataPath>List.DefaultPicture</RowPictureDataPath><ChildItems><LabelField name="Status" id="8"><DataPath>List.Status</DataPath><TitleLocation>None</TitleLocation></LabelField></ChildItems></Table></ChildItems>"#;
        let detached = layout
            .replace("<DataPath>List</DataPath>", "")
            .replace("<DataPath>List.Status</DataPath>", "")
            .replace(
                "<RowPictureDataPath>List.DefaultPicture</RowPictureDataPath>",
                "",
            );
        let main = root(
            &format!("{layout}{}", attribute("List", 2, "cfg:DynamicList")),
            "",
        );
        let local = attribute("List", 20, "cfg:DynamicList");
        let source = root(
            &format!("{layout}{local}"),
            &snapshot_of(&format!("{detached}{local}")),
        );
        let projected =
            project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).unwrap();
        let output = String::from_utf8(projected).unwrap();
        let expected = root(
            &format!("{layout}{local}"),
            &snapshot_of(&format!("{layout}{local}")),
        );
        assert!(crate::equal_ignoring_source_formatting(
            output.as_bytes(),
            expected.as_bytes()
        ));

        let source = source.replacen(r#"id="20""#, r#"id="22""#, 1);
        assert!(project_inherited_form_bindings(source.as_bytes(), main.as_bytes()).is_none());
    }

    #[test]
    fn restores_button_binding_after_the_saved_inherited_command() {
        use crate::source_defaults::project_implicit_button_command_names;

        let layout = |command: &str, binding: &str| {
            format!(
                r#"<ChildItems><Button name="CreateNote" id="7"><Type>UsualButton</Type>{command}{binding}<ExtendedTooltip name="CreateNoteTip" id="8"/></Button><Table name="RowsView" id="9"><DataPath>Rows</DataPath></Table></ChildItems>"#
            )
        };
        let command = "<CommandName>CommonCommand.CreateSubjectNote</CommandName>";
        let binding = "<DataPath>Items.RowsView.CurrentData.Ref</DataPath>";
        let local = attribute("Rows", 1000002, "cfg:DynamicList");
        let main_layout = layout(command, binding);
        let main = root(
            &format!("{main_layout}{}", attribute("Rows", 5, "cfg:DynamicList")),
            "",
        );
        let authored = root(
            &format!("{}{local}", layout("", binding)),
            &snapshot_of(&format!("{}{local}", layout(command, ""))),
        );
        let projected = project_inherited_form_bindings(authored.as_bytes(), main.as_bytes())
            .expect("saved inherited binding and command are projected");
        let native_layout = format!("{}{local}", layout("<CommandName>0</CommandName>", binding));
        let native = root(&native_layout, &snapshot_of(&native_layout));
        let normalized = project_implicit_button_command_names(&projected, native.as_bytes())
            .expect("the active inherited command remains absent from source");
        assert!(crate::equal_ignoring_source_formatting(
            &normalized,
            native.as_bytes()
        ));
    }
}
