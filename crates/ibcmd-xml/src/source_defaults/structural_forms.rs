//! Native readback spellings with an exact, independently known storage identity.

use super::{attr, elements, namespace};
use crate::{AttributeKind, LexicalPolicy, QName, XmlElement, XmlNode, XmlReader, XmlWriter};

const FORM_NS: &str = "http://v8.1c.ru/8.3/xcf/logform";
const CORE_NS: &str = "http://v8.1c.ru/8.1/data/core";
const SETTINGS_NS: &str = "http://v8.1c.ru/8.1/data-composition-system/settings";
const CONFIG_NS: &str = "http://v8.1c.ru/8.1/data/enterprise/current-config";
const FILTER_TYPE: &str = "dcsset:Filter";
const WRITE_EVENT: &str = "AfterWriteAtServer";
// The named and raw event both have this identifier in the managed-form record.
const WRITE_EVENT_ID: &str = "213d1900-dcad-4616-9f20-3f077156a40f";

fn form_root(element: &XmlElement) -> bool {
    element.name().raw() == "Form"
        && namespace(element) == Some(FORM_NS)
        && attr(element, "version") == Some("2.20")
        && attr(element, "xml:space").is_none()
}

fn declares(element: &XmlElement, prefix: &str, uri: &str) -> bool {
    element.attributes().iter().any(|attribute| {
        matches!(attribute.kind(), AttributeKind::Namespace(Some(name)) if name == prefix)
            && attribute.value() == uri
    })
}

fn unqualified(element: &XmlElement) -> bool {
    element.name().prefix().is_none()
        && element.attributes().iter().all(|attribute| {
            matches!(attribute.kind(), AttributeKind::Ordinary(name) if name.raw() != "xml:space")
        })
}

fn unique_element<'a>(
    parent: &'a XmlElement,
    name: &str,
    matches: impl Fn(&XmlElement) -> bool,
) -> Option<&'a XmlElement> {
    let mut matches =
        elements(parent).filter(|element| element.name().local() == name && matches(element));
    let element = matches.next()?;
    matches.next().is_none().then_some(element)
}

fn project_path(
    expected: &XmlElement,
    actual: &XmlElement,
    path: &[&str],
    project: &impl Fn(&XmlElement, &XmlElement) -> Option<XmlElement>,
) -> Option<XmlElement> {
    let Some((part, remainder)) = path.split_first() else {
        return project(expected, actual);
    };
    let mut replacements = expected
        .children()
        .iter()
        .enumerate()
        .filter_map(|(index, child)| {
            let XmlNode::Element(element) = child else {
                return None;
            };
            if element.name().raw() != *part || !unqualified(element) {
                return None;
            }
            let same_identity = |other: &XmlElement| {
                if *part == "AdditionalColumns" {
                    // A column name/id can recur on different tabular sections.
                    attr(element, "table").is_some_and(|table| {
                        !table.trim().is_empty() && attr(other, "table") == Some(table)
                    })
                } else {
                    attr(other, "id") == attr(element, "id")
                        && attr(other, "name") == attr(element, "name")
                }
            };
            unique_element(expected, part, same_identity)?;
            let other = unique_element(actual, part, same_identity)?;
            if other.name() != element.name() || !unqualified(other) {
                return None;
            }
            Some((index, project_path(element, other, remainder, project)?))
        })
        .peekable();
    replacements.peek()?;
    let children = expected
        .children()
        .iter()
        .enumerate()
        .map(
            |(index, child)| match replacements.next_if(|(replace_at, _)| *replace_at == index) {
                Some((_, replacement)) => XmlNode::Element(replacement),
                None => child.clone(),
            },
        )
        .collect();
    Some(expected.with_children(children))
}

fn bare_text(element: &XmlElement) -> Option<&str> {
    let [XmlNode::Text(text)] = element.children() else {
        return None;
    };
    Some(text.value())
}

fn replace_child(parent: &XmlElement, old: &XmlElement, new: &XmlElement) -> XmlElement {
    parent.with_children(
        parent
            .children()
            .iter()
            .map(|child| match child {
                XmlNode::Element(element) if std::ptr::eq(element, old) => {
                    XmlNode::Element(new.clone())
                }
                _ => child.clone(),
            })
            .collect(),
    )
}

fn project_filter_type(
    expected: &XmlElement,
    actual: &XmlElement,
    filter_id: &str,
) -> Option<XmlElement> {
    let old = unique_element(expected, "Type", |_| true)?;
    let new = unique_element(actual, "TypeId", |_| true)?;
    if old.name().raw() != "v8:Type"
        || new.name().raw() != "v8:TypeId"
        || !old.attributes().is_empty()
        || !new.attributes().is_empty()
        || bare_text(old) != Some(FILTER_TYPE)
        || bare_text(new) != Some(filter_id)
        || elements(expected).any(|child| child.name().local() == "TypeId")
        || elements(actual).any(|child| child.name().local() == "Type")
    {
        return None;
    }
    Some(replace_child(expected, old, new))
}

fn project_event_pair(
    expected: &XmlElement,
    actual: &XmlElement,
    name: &str,
    identifier: &str,
    mode: &str,
) -> Option<XmlElement> {
    let same_binding = |element: &XmlElement| {
        element.attributes().len() == 2
            && attr(element, "callType") == Some(mode)
            && bare_text(element).is_some_and(|method| !method.trim().is_empty())
    };
    let named = unique_element(expected, "Event", |element| {
        attr(element, "name") == Some(name)
    })?;
    let identified = unique_element(actual, "Event", |element| {
        attr(element, "name") == Some(identifier)
    })?;
    if named.name().raw() != "Event"
        || identified.name() != named.name()
        || !same_binding(named)
        || !same_binding(identified)
        || bare_text(named) != bare_text(identified)
        || elements(expected).any(|element| attr(element, "name") == Some(identifier))
        || elements(actual).any(|element| attr(element, "name") == Some(name))
    {
        return None;
    }
    Some(replace_child(expected, named, identified))
}

fn project_root_events(
    source: &XmlElement,
    native: &XmlElement,
    pairs: &[(&str, &str, &str)],
    projected: &mut Option<XmlElement>,
) {
    for (name, identifier, mode) in pairs {
        if let Some(events) = project_path(
            projected.as_ref().unwrap_or(source),
            native,
            &["Events"],
            &|expected, actual| project_event_pair(expected, actual, name, identifier, mode),
        ) {
            *projected = Some(events);
        }
    }
}

#[derive(Clone, Copy)]
enum WriteExtension {
    Catalog,
    Document,
}

fn write_extension(form: &XmlElement) -> Result<Option<(WriteExtension, &XmlElement)>, ()> {
    let mut sections = elements(form).filter(|element| element.name().local() == "Attributes");
    let Some(attributes) = sections.next() else {
        return Ok(None);
    };
    if sections.next().is_some() || !unqualified(attributes) {
        return Err(());
    }
    let mut main = None;
    for attribute in elements(attributes) {
        let mut fields =
            elements(attribute).filter(|field| field.name().local() == "MainAttribute");
        let Some(field) = fields.next() else {
            continue;
        };
        if fields.next().is_some()
            || attribute.name().raw() != "Attribute"
            || !unqualified(attribute)
            || field.name().raw() != "MainAttribute"
            || !field.attributes().is_empty()
        {
            return Err(());
        }
        match bare_text(field) {
            Some("true") if main.is_none() => main = Some(attribute),
            Some("false") => (),
            _ => return Err(()),
        }
    }
    let Some(attribute) = main else {
        return Ok(None);
    };
    if !declares(form, "v8", CORE_NS) || !declares(form, "cfg", CONFIG_NS) {
        return Err(());
    }
    let spec = unique_element(attribute, "Type", |_| true).ok_or(())?;
    if spec.name().raw() != "Type" || !spec.attributes().is_empty() {
        return Err(());
    }
    let mut leaves = elements(spec);
    let leaf = leaves.next().ok_or(())?;
    if leaves.next().is_some() || leaf.name().raw() != "v8:Type" || !leaf.attributes().is_empty() {
        return Err(());
    }
    let (class, owner) = bare_text(leaf)
        .and_then(|value| value.split_once('.'))
        .ok_or(())?;
    if owner.is_empty() || owner.contains(['.', ':']) || QName::new(owner).is_err() {
        return Err(());
    }
    let extension = match class {
        "cfg:CatalogObject" => WriteExtension::Catalog,
        "cfg:DocumentObject" => WriteExtension::Document,
        _ => return Err(()),
    };
    Ok(Some((extension, attribute)))
}

/// Partial import accepts a localized Title immediately after the catalog
/// item scope. The writer emits Title first. Move just those two unique
/// root properties and compare the entire document, including both values.
pub fn partial_form_title_order_equal(expected: &[u8], actual: &[u8]) -> bool {
    let (Ok(source), Ok(back)) = (
        XmlReader::from_slice(expected),
        XmlReader::from_slice(actual),
    ) else {
        return false;
    };
    let root = source.root();
    if root.name().raw() != "Form"
        || namespace(root) != Some(FORM_NS)
        || !matches!(attr(root, "version"), Some("2.20" | "2.21" | "2.22"))
        || attr(root, "xml:space").is_some()
        || !declares(root, "v8", CORE_NS)
        || super::scalar(root, "UseForFoldersAndItems") != Some("Items")
        || unique_element(root, "UseForFoldersAndItems", |_| true).is_none()
        || unique_element(root, "Title", |_| true).is_none()
        || elements(root).any(|e| e.name().local() == "BaseForm")
    {
        return false;
    }
    let mut nodes =
        root.children().iter().enumerate().filter(
            |(_, node)| !matches!(node, XmlNode::Text(text) if text.value().trim().is_empty()),
        );
    let (Some((scope, XmlNode::Element(first))), Some((title, XmlNode::Element(second)))) =
        (nodes.next(), nodes.next())
    else {
        return false;
    };
    if first.name().raw() != "UseForFoldersAndItems"
        || second.name().raw() != "Title"
        || !second.attributes().is_empty()
        || !elements(second).any(|e| e.name().raw() == "v8:item")
    {
        return false;
    }
    let mut children = root.children().to_vec();
    children.swap(scope, title);
    super::documents_equal(&source.with_root(root.with_children(children)), &back)
}

fn project_catalog_item_scope(source: &XmlElement, native: &XmlElement) -> Option<XmlElement> {
    const PROPERTY: &str = "UseForFoldersAndItems";
    const DEFAULT: &str = "Items";
    if !matches!(
        write_extension(source),
        Ok(Some((WriteExtension::Catalog, _)))
    ) || elements(source).any(|element| element.name().local() == PROPERTY)
    {
        return None;
    }
    let actual = unique_element(native, PROPERTY, |_| true)?;
    if actual.name().raw() != PROPERTY
        || !actual.attributes().is_empty()
        || bare_text(actual) != Some(DEFAULT)
    {
        return None;
    }
    let mut children = source.children().to_vec();
    super::complete(&mut children, Some(native), PROPERTY, DEFAULT);
    Some(source.with_children(children))
}

/// Native write-event identifiers whose meaning depends on the main attribute.
/// `main` is the main form selected by the adopted descriptor's exact UUID.
pub fn project_form_bound_write_events(
    expected: &[u8],
    actual: &[u8],
    main: &[u8],
) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let actual = XmlReader::from_slice(actual).ok()?;
    let main = XmlReader::from_slice(main).ok()?;
    let (source, native, main) = (expected.root(), actual.root(), main.root());
    if !form_root(source) || !form_root(native) || !form_root(main) {
        return None;
    }
    let extension = match write_extension(source).ok()? {
        Some((extension, _)) => extension,
        None => {
            let (extension, inherited) = write_extension(main).ok()??;
            let id = attr(inherited, "id").filter(|id| id.parse::<u64>().is_ok_and(|id| id > 0))?;
            let name = attr(inherited, "name").filter(|name| !name.is_empty())?;
            if elements(source)
                .filter(|collection| collection.name().local() == "Attributes")
                .flat_map(elements)
                .any(|attribute| {
                    attr(attribute, "id") == Some(id) || attr(attribute, "name") == Some(name)
                })
            {
                return None;
            }
            extension
        }
    };
    let (before_write, before_server) = match extension {
        WriteExtension::Catalog => (
            "9cc34712-da5f-4faa-a653-343d2085fbe8",
            "bf0ac0e1-bcbb-4dfe-8fc4-0b1923b461a6",
        ),
        WriteExtension::Document => (
            "8a5894c9-d2ff-4c1d-b433-89cc352bbfbc",
            "8f42e083-be92-4102-b1f0-fa58452c1a63",
        ),
    };
    let mut projected = None;
    project_root_events(
        source,
        native,
        &[
            ("BeforeWrite", before_write, "Before"),
            ("BeforeWriteAtServer", before_server, "After"),
        ],
        &mut projected,
    );
    XmlWriter::to_vec(&expected.with_root(projected?), LexicalPolicy::Preserve).ok()
}

/// CF load, 8.5.1.1150: the native XML import/export of the nine #966 forms
/// materializes defaults and orders adjacent input properties. Project only
/// the source, then compare the entire form, including all command bindings.
pub fn managed_form_load_equal(expected: &[u8], actual: &[u8]) -> bool {
    let (Ok(source), Ok(back)) = (
        XmlReader::from_slice(expected),
        XmlReader::from_slice(actual),
    ) else {
        return false;
    };
    let root = source.root();
    let bars = super::project_table_bars(root);
    if let Some(projected) = &bars
        && super::documents_equal(&source.with_root(projected.clone()), &back)
    {
        return true;
    }
    load_form_defaults(expected, bars.as_ref().unwrap_or(root), back.root())
        .is_some_and(|updated| super::documents_equal(&source.with_root(updated), &back))
}

/// Apply the same file-load defaults when explaining a partial mismatch.
pub fn project_managed_form_load(expected: &[u8], actual: &[u8]) -> Option<Vec<u8>> {
    let source = XmlReader::from_slice(expected).ok()?;
    let back = XmlReader::from_slice(actual).ok()?;
    let bars = super::project_table_bars(source.root());
    let root = bars.as_ref().unwrap_or(source.root());
    let projected = load_form_defaults(expected, root, back.root()).or(bars)?;
    XmlWriter::to_vec(&source.with_root(projected), LexicalPolicy::Preserve).ok()
}

fn load_form_defaults(expected: &[u8], root: &XmlElement, back: &XmlElement) -> Option<XmlElement> {
    if root.name().raw() != "Form"
        || namespace(root) != Some(FORM_NS)
        || attr(root, "version") != Some("2.21")
        || attr(root, "xml:space").is_some()
        || elements(root).any(|e| e.name().raw() == "BaseForm")
    {
        return None;
    }
    let mut projected = project_path(
        root,
        back,
        &["ChildItems", "LabelDecoration", "Title"],
        &|title, native| {
            if !title.attributes().is_empty()
                || native.attributes().len() != 1
                || attr(native, "formatted") != Some("false")
            {
                return None;
            }
            Some(native.with_children(title.children().to_vec()))
        },
    );
    if declares(root, "v8", CORE_NS)
        && declares(root, "xs", "http://www.w3.org/2001/XMLSchema")
        && let Some(updated) = project_path(
            projected.as_ref().unwrap_or(root),
            back,
            &["Parameters", "Parameter", "Type"],
            &|ty, _| {
                if elements(ty).count() != 1 || super::scalar(ty, "v8:Type") != Some("xs:string") {
                    return None;
                }
                let qualifiers = XmlReader::from_slice(
                    concat!(
                        "<v8:StringQualifiers>",
                        "<v8:Length>0</v8:Length>",
                        "<v8:AllowedLength>Variable</v8:AllowedLength>",
                        "</v8:StringQualifiers>"
                    )
                    .as_bytes(),
                )
                .ok()?;
                let mut children = ty.children().to_vec();
                children.push(XmlNode::Element(qualifiers.root().clone()));
                Some(ty.with_children(children))
            },
        )
    {
        projected = Some(updated);
    }
    if let Some(updated) = project_path(
        projected.as_ref().unwrap_or(root),
        back,
        &["ChildItems", "Table", "ChildItems", "InputField"],
        &|input, _| {
            let title = unique_element(input, "Title", |_| true)?;
            let readonly = unique_element(input, "ReadOnly", |_| true)?;
            if title.name().raw() != "Title" || super::scalar(input, "ReadOnly") != Some("true") {
                return None;
            }
            let mut children = input.children().to_vec();
            let index = |target| {
                input
                    .children()
                    .iter()
                    .position(|node| matches!(node, XmlNode::Element(e) if std::ptr::eq(e, target)))
            };
            let (a, b) = (index(title)?, index(readonly)?);
            if a >= b
                || !children[a + 1..b]
                    .iter()
                    .all(|n| matches!(n, XmlNode::Text(t) if t.value().trim().is_empty()))
            {
                return None;
            }
            children.swap(a, b);
            Some(input.with_children(children))
        },
    ) {
        projected = Some(updated);
    }
    // Reuse the writer's deterministic service IDs. Take only the empty
    // table tooltip from that projection, never other generated controls.
    if let Some(services) = super::project_implicit_form_control_services(expected)
        && let Ok(completed) = XmlReader::from_slice(&services)
        && let Some(updated) = project_path(
            projected.as_ref().unwrap_or(root),
            completed.root(),
            &["ChildItems", "Table"],
            &|table, generated| {
                if elements(table).any(|e| e.name().local() == "ExtendedTooltip") {
                    return None;
                }
                let tip = unique_element(generated, "ExtendedTooltip", |_| true)?;
                let mut children = table.children().to_vec();
                let bar = unique_element(table, "AutoCommandBar", |_| true)?;
                let at = table
                    .children()
                    .iter()
                    .position(|n| matches!(n, XmlNode::Element(e) if std::ptr::eq(e, bar)))?;
                children.insert(at + 1, XmlNode::Element(tip.clone()));
                Some(table.with_children(children))
            },
        )
    {
        projected = Some(updated);
    }
    projected
}

/// Project the exact native readback spelling for a known form field. Every
/// other property and the rest of the document remain subject to comparison.
pub fn project_form_structural_readback(expected: &[u8], actual: &[u8]) -> Option<Vec<u8>> {
    let expected = XmlReader::from_slice(expected).ok()?;
    let actual = XmlReader::from_slice(actual).ok()?;
    let (source, native) = (expected.root(), actual.root());
    if !form_root(source) || !form_root(native) {
        return None;
    }
    let mut projected = None;
    if declares(source, "v8", CORE_NS)
        && declares(native, "v8", CORE_NS)
        && declares(source, "dcsset", SETTINGS_NS)
        && let Ok(filter) = ibcmd_schema::bundled_dcs_filter_policy()
    {
        projected = project_path(
            source,
            native,
            &["Attributes", "Attribute", "Columns"],
            &|left, right| {
                // Both layouts store the same typed column record.
                let project = |a: &XmlElement, b: &XmlElement| {
                    project_filter_type(a, b, filter.comparison_storage_record_type_uuid())
                };
                let direct = project_path(left, right, &["Column", "Type"], &project);
                project_path(
                    direct.as_ref().unwrap_or(left),
                    right,
                    &["AdditionalColumns", "Column", "Type"],
                    &project,
                )
                .or(direct)
            },
        );
    }
    project_root_events(
        source,
        native,
        &[
            (WRITE_EVENT, WRITE_EVENT_ID, "After"),
            (
                "OnReadAtServer",
                "390d5e4b-e732-4c88-8748-9e211a416984",
                "After",
            ),
        ],
        &mut projected,
    );
    if let Some(table) = project_path(
        projected.as_ref().unwrap_or(source),
        native,
        &["ChildItems", "Table"],
        &|left, right| {
            if attr(left, "id")
                .and_then(|id| id.parse::<u64>().ok())
                .is_none_or(|id| id == 0)
                || attr(left, "name").is_none_or(str::is_empty)
            {
                return None;
            }
            project_path(left, right, &["Events"], &|expected, actual| {
                project_event_pair(
                    expected,
                    actual,
                    "Selection",
                    "1282f000-23b6-4887-87f4-9e8e79db3d32",
                    "ChangeAndValidate",
                )
            })
        },
    ) {
        projected = Some(table);
    }
    if let Some(scope) = project_catalog_item_scope(projected.as_ref().unwrap_or(source), native) {
        projected = Some(scope);
    }
    XmlWriter::to_vec(&expected.with_root(projected?), LexicalPolicy::Preserve).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source_comparison::equal_ignoring_source_formatting;

    fn form(body: &str) -> String {
        format!(
            "<Form xmlns='{FORM_NS}' xmlns:v8='{CORE_NS}' xmlns:dcsset='{SETTINGS_NS}' xmlns:cfg='{CONFIG_NS}' version='2.20'>{body}</Form>"
        )
    }

    fn filter(type_leaf: &str) -> String {
        format!(
            "<Attributes><Attribute name='Settings' id='1'><Columns><Column name='Filter' id='2'><Type>{type_leaf}</Type></Column></Columns></Attribute></Attributes>"
        )
    }

    fn event(name: &str, call_type: &str, method: &str) -> String {
        format!("<Events><Event name='{name}' callType='{call_type}'>{method}</Event></Events>")
    }

    fn project(expected: &str, actual: &str) -> Option<Vec<u8>> {
        project_form_structural_readback(expected.as_bytes(), actual.as_bytes())
    }

    #[test]
    fn known_event_and_column_spellings_project_together() {
        let known = filter("<v8:Type>dcsset:Filter</v8:Type>");
        let identified = filter("<v8:TypeId>f6841c6b-6c71-4c82-ae9e-d08b49db326c</v8:TypeId>");
        let (expected, actual) = (
            form(&format!(
                "{}{known}",
                event(WRITE_EVENT, "After", "HandleWrite")
            )),
            form(&format!(
                "{}{identified}",
                event(WRITE_EVENT_ID, "After", "HandleWrite")
            )),
        );
        let projected = project(&expected, &actual).expect("the two exact native identities");
        assert!(equal_ignoring_source_formatting(
            &projected,
            actual.as_bytes()
        ));
        assert!(project(&actual, &actual).is_none());
    }

    #[test]
    fn form_event_projection_requires_exact_root_handler_and_call_mode() {
        let known = event(WRITE_EVENT, "After", "HandleWrite");
        let identified = event(WRITE_EVENT_ID, "After", "HandleWrite");
        for mismatch in [
            event(WRITE_EVENT_ID, "Before", "HandleWrite"),
            event(WRITE_EVENT_ID, "After", "OtherMethod"),
            event(
                "390d5e4b-e732-4c88-8748-9e211a416984",
                "After",
                "HandleWrite",
            ),
            identified.replace("<Events>", "<Events xmlns='urn:unrelated'>"),
            identified.replace("<Event ", "<other:Event xmlns:other='urn:unrelated' "),
        ] {
            assert!(
                project(&form(&known), &form(&mismatch)).is_none(),
                "{mismatch}"
            );
        }
        let under_button = |events| {
            form(&format!(
                "<ChildItems><Button name='Write' id='2'>{events}</Button></ChildItems>"
            ))
        };
        assert!(project(&under_button(&known), &under_button(&identified)).is_none());
    }

    #[test]
    fn ambiguous_write_events_require_the_matching_main_attribute_family() {
        let expected = form(&event("BeforeWrite", "Before", "HandleWrite"));
        let catalog = form(&event(
            "9cc34712-da5f-4faa-a653-343d2085fbe8",
            "Before",
            "HandleWrite",
        ));
        let document = form(&event(
            "8a5894c9-d2ff-4c1d-b433-89cc352bbfbc",
            "Before",
            "HandleWrite",
        ));
        let main_form = |class| {
            form(&format!(
                "<Attributes><Attribute name='Object' id='1'><Type><v8:Type>cfg:{class}.Sample</v8:Type></Type><MainAttribute>true</MainAttribute></Attribute></Attributes>"
            ))
        };
        for (class, actual, other) in [
            ("CatalogObject", &catalog, &document),
            ("DocumentObject", &document, &catalog),
        ] {
            let main = main_form(class);
            let projected = project_form_bound_write_events(
                expected.as_bytes(),
                actual.as_bytes(),
                main.as_bytes(),
            )
            .expect("the main form establishes the family");
            assert!(equal_ignoring_source_formatting(
                &projected,
                actual.as_bytes()
            ));
            assert!(
                project_form_bound_write_events(
                    expected.as_bytes(),
                    other.as_bytes(),
                    main.as_bytes()
                )
                .is_none()
            );
            let rebound = main.replace(CONFIG_NS, "urn:unrelated");
            assert!(
                project_form_bound_write_events(
                    expected.as_bytes(),
                    actual.as_bytes(),
                    rebound.as_bytes()
                )
                .is_none()
            );
            let shadowed = form(&format!(
                "{}<Attributes><Attribute name='Object' id='1'><MainAttribute>false</MainAttribute></Attribute></Attributes>",
                event("BeforeWrite", "Before", "HandleWrite")
            ));
            assert!(
                project_form_bound_write_events(
                    shadowed.as_bytes(),
                    actual.as_bytes(),
                    main.as_bytes()
                )
                .is_none()
            );
        }
    }

    #[test]
    fn table_selection_requires_the_exact_event_and_same_table() {
        let selection = |tag, id, event_id| {
            form(&format!(
                "<ChildItems><{tag} name='List' id='{id}'>{}</{tag}></ChildItems>",
                event(event_id, "ChangeAndValidate", "SelectRow")
            ))
        };
        let expected = selection("Table", 5, "Selection");
        let identifier = "1282f000-23b6-4887-87f4-9e8e79db3d32";
        let actual = selection("Table", 5, identifier);
        let projected = project(&expected, &actual).expect("exact table Selection GUID");
        assert!(equal_ignoring_source_formatting(
            &projected,
            actual.as_bytes()
        ));
        assert!(project(&expected, &selection("Table", 6, identifier)).is_none());
        assert!(
            project(
                &selection("Button", 5, "Selection"),
                &selection("Button", 5, identifier)
            )
            .is_none()
        );
    }

    #[test]
    fn only_an_omitted_catalog_item_scope_can_materialize_items() {
        let catalog = "<Attributes><Attribute name='Object' id='1'><Type><v8:Type>cfg:CatalogObject.Sample</v8:Type></Type><MainAttribute>true</MainAttribute></Attribute></Attributes>";
        let source = form(catalog);
        let actual = form(&format!(
            "<UseForFoldersAndItems>Items</UseForFoldersAndItems>{catalog}"
        ));
        let projected = project(&source, &actual).expect("the catalog scope defaults to Items");
        assert!(equal_ignoring_source_formatting(
            &projected,
            actual.as_bytes()
        ));
        let folders = actual.replace(">Items<", ">Folders<");
        assert!(project(&source, &folders).is_none());
        assert!(project(&folders, &actual).is_none());
        assert!(project(&source.replace("CatalogObject", "DocumentObject"), &actual).is_none());
    }

    #[test]
    fn additional_filter_columns_use_their_own_table_identity() {
        let columns = |leaf: &str| {
            let group = |table: &str| {
                format!(
                    "<AdditionalColumns table='{table}'><Column name='Filter' id='2'><Type>{leaf}</Type></Column></AdditionalColumns>"
                )
            };
            form(&format!(
                "<Attributes><Attribute name='Object' id='1'><Columns><Column name='Direct' id='3'><Type>{leaf}</Type></Column>{}{}</Columns></Attribute></Attributes>",
                group("Object.Items"),
                group("Object.Services")
            ))
        };
        let known = columns("<v8:Type>dcsset:Filter</v8:Type>");
        let identified = columns("<v8:TypeId>f6841c6b-6c71-4c82-ae9e-d08b49db326c</v8:TypeId>");
        let projected = project(&known, &identified).expect("both table columns");
        assert!(equal_ignoring_source_formatting(
            &projected,
            identified.as_bytes()
        ));
        for mismatch in [
            identified.replace("Object.Services", "Object.Items"),
            identified.replace("Object.Items", "Object.Unknown"),
            identified.replace("table=", "xmlns:v8='urn:other' table="),
            identified.replacen("f6841c6b", "abcabcab", 2),
        ] {
            assert!(
                project(&known, &mismatch)
                    .is_none_or(|xml| !equal_ignoring_source_formatting(&xml, mismatch.as_bytes()))
            );
        }
        assert!(project(&known.replace(SETTINGS_NS, "urn:other"), &identified).is_none());
    }

    #[test]
    fn form_column_projection_requires_exact_type_identity_and_namespace() {
        let known = filter("<v8:Type>dcsset:Filter</v8:Type>");
        let identified = filter("<v8:TypeId>f6841c6b-6c71-4c82-ae9e-d08b49db326c</v8:TypeId>");
        for mismatch in [
            identified.replace(
                "f6841c6b-6c71-4c82-ae9e-d08b49db326c",
                "6482d98f-5a9a-4461-a12b-aa84643f0685",
            ),
            identified.replace("<v8:TypeId>", "<v8:TypeId xmlns:v8='urn:unrelated'>"),
            identified.replace("<Columns>", "<Columns xmlns:v8='urn:unrelated'>"),
            identified.replace("id='2'", "id='3'"),
        ] {
            assert!(
                project(&form(&known), &form(&mismatch)).is_none(),
                "{mismatch}"
            );
        }
        let rebound = form(&known).replace(SETTINGS_NS, "urn:unrelated");
        assert!(project(&rebound, &form(&identified)).is_none());
        let expected = form(
            "<Attributes><Attribute name='Filter' id='2'><Type><v8:Type>dcsset:Filter</v8:Type></Type></Attribute></Attributes>",
        );
        assert!(project(&expected, &form(&identified)).is_none());
    }
}
