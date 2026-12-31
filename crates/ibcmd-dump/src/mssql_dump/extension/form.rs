//! The forms of an extension.
//!
//! An extension keeps its forms in the ordinary form body. A form saved by an
//! older platform lacks members its items have since received: the platform
//! completes them in memory on load, taking the ids of the new items from the
//! id after the largest one of the form ([`upgrade_items`]). (The base form of
//! an adopted form and the call types of its handlers are written with the form
//! itself, from the facts `form_extension::form_adoption` reads;
//! [`check_call_types`] checks those of the adopted form that has no base form record.)

use ibcmd_form_body::form_body::InheritedFormTable;
use std::collections::BTreeMap;

const EOL: &str = "\r\n";

/// Checks the call types the form writer spelled on an adopted form without
/// BaseForm (`form_extension::adoption_without_base_form`) against its stored
/// event blocks: every event handler says the call type its block stores.
pub(crate) fn check_call_types(
    xml: &str,
    adoption: &ibcmd_form_body::FormAdoption,
) -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    use ibcmd_form_body::{CALL_TYPES, form_body::V85_ONLY_EVENTS};
    let document = ibcmd_xml::XmlReader::from_slice(xml.as_bytes())
        .context("the adopted form XML is invalid")?;
    if document.root().children().iter().any(|node| matches!(node, ibcmd_xml::XmlNode::Element(element) if element.name().local() == "BaseForm")) {
        return Ok(());
    }
    let blocks = adoption.event_blocks.borrow();
    let mut written = BTreeMap::new();
    let mut pending = vec![("", document.root())];
    while let Some((parent, node)) = pending.pop() {
        let attr = |name: &str| {
            node.attributes().iter().find_map(|attr| match attr.kind() {
                ibcmd_xml::AttributeKind::Ordinary(key) if key.raw() == name => Some(attr.value()),
                _ => None,
            })
        };
        let owner = attr("name").unwrap_or(parent);
        pending.extend(
            node.children()
                .iter()
                .rev()
                .filter_map(|child| match child {
                    ibcmd_xml::XmlNode::Element(element) => Some((owner, element)),
                    _ => None,
                }),
        );
        let handler = || {
            node.children()
                .iter()
                .filter_map(|child| match child {
                    ibcmd_xml::XmlNode::Text(text) => Some(text.value()),
                    ibcmd_xml::XmlNode::CData(text) => Some(text.value()),
                    _ => None,
                })
                .collect::<String>()
        };
        if node.name().local() != "Event" {
            continue;
        }
        let event = attr("name").context("form event has no name")?;
        let handler = handler();
        written.entry(parent).or_insert_with(Vec::new).push((
            event,
            handler,
            attr("callType").context("form event has no call type")?,
        ));
    }
    // Owner-specific readers resolve aliases and order, but can drop a
    // whole collection before mark_events sees it. Check multiplicity against
    // the original layout independently of that projection.
    let mut remaining = BTreeMap::new();
    for (_, handler, mode) in written.values().flatten() {
        *remaining.entry((handler.as_str(), *mode)).or_insert(0usize) += 1;
    }
    for binding in &adoption.stored_events {
        let key = (
            binding.handler.trim(),
            CALL_TYPES[usize::from(binding.code)],
        );
        let count = remaining
            .get_mut(&key)
            .filter(|count| **count > 0)
            .with_context(|| {
                format!(
                    "missing stored event {} / {}",
                    binding.event, binding.handler
                )
            })?;
        *count -= 1;
    }
    ensure!(
        blocks.len() == written.len(),
        "adopted form event owners differ"
    );
    for (owner, bindings) in written {
        let stored = blocks
            .get(owner)
            .with_context(|| format!("unexpected events on {owner}"))?;
        ensure!(
            stored.len() == bindings.len(),
            "wrong event count on {owner}"
        );
        for (binding, (name, handler, mode)) in stored.iter().zip(bindings) {
            ensure!(
                (binding.name == name || V85_ONLY_EVENTS.contains(&(binding.name.as_str(), name)))
                    && binding.handler == handler
                    && binding
                        .stored_code
                        .and_then(|code| CALL_TYPES.get(usize::from(code)))
                        .copied()
                        == Some(mode),
                "adopted form event {owner}.{name}/{handler} ({mode}) differs from its stored binding"
            );
        }
    }
    Ok(())
}
/// The value of an XML attribute in the text of a start tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let marker = format!(" {name}=\"");
    let start = tag.find(&marker)? + marker.len();
    let length = tag[start..].find('"')?;
    Some(&tag[start..start + length])
}

fn depth_of(line: &str) -> usize {
    line.bytes().take_while(|byte| *byte == b'\t').count()
}

/// The start tag a line consists of, when it consists of nothing else.
struct StartTag<'a> {
    name: &'a str,
    attributes: &'a str,
    self_closed: bool,
}

fn start_tag(line: &str) -> Option<StartTag<'_>> {
    let text = line.trim_start_matches('\t');
    let inner = text.strip_prefix('<')?;
    if inner.starts_with('/') || inner.starts_with('?') || inner.contains('<') {
        return None;
    }
    let inner = inner.strip_suffix('>')?;
    let (inner, self_closed) = match inner.strip_suffix('/') {
        Some(inner) => (inner, true),
        None => (inner, false),
    };
    let name_end = inner.find(' ').unwrap_or(inner.len());
    Some(StartTag {
        name: &inner[..name_end],
        attributes: &inner[name_end..],
        self_closed,
    })
}

/// The last line of the element that starts at `start` (the line itself for an
/// element written on one line).
fn element_end(lines: &[&str], start: usize) -> usize {
    match start_tag(lines[start]) {
        Some(tag) if !tag.self_closed => {
            let depth = depth_of(lines[start]);
            (start + 1..lines.len())
                .find(|&index| {
                    depth_of(lines[index]) == depth
                        && lines[index].trim_start_matches('\t').starts_with("</")
                })
                .unwrap_or(lines.len() - 1)
        }
        // A self-closed tag or an element with its content on the line.
        _ => start,
    }
}

/// The tag name of the element written at `line`.
fn element_name(line: &str) -> Option<&str> {
    let text = line.trim_start_matches('\t').strip_prefix('<')?;
    if text.starts_with('/') || text.starts_with('?') {
        return None;
    }
    let end = text.find([' ', '>', '/']).unwrap_or(text.len());
    Some(&text[..end])
}

/// The id of the largest item and the types of the form attributes.
struct FormFacts {
    region_end: usize,
    max_id: i64,
    attribute_types: Vec<(String, String)>,
    has_base_form: bool,
}

fn form_facts(lines: &[&str]) -> FormFacts {
    let region_end = lines
        .iter()
        .position(|line| {
            matches!(*line, "\t<Attributes>" | "\t<Commands>" | "\t<Parameters>")
                || line.starts_with("\t<BaseForm")
        })
        .unwrap_or(lines.len());
    let mut max_id = 0i64;
    for line in &lines[..region_end] {
        if let Some(tag) = start_tag(line)
            && let Some(id) = attribute(tag.attributes, "id").and_then(|id| id.parse::<i64>().ok())
        {
            max_id = max_id.max(id);
        }
    }
    let base_form = lines
        .iter()
        .position(|line| line.starts_with("\t<BaseForm"))
        .unwrap_or(lines.len());
    let mut attribute_types = Vec::new();
    let mut current = None::<String>;
    for line in &lines[region_end..base_form.max(region_end)] {
        if line.starts_with("\t\t<Attribute ")
            && let Some(tag) = start_tag(line)
        {
            current = attribute(tag.attributes, "name").map(str::to_owned);
        } else if let Some(name) = current.as_ref()
            && let Some(rest) = line.trim_start_matches('\t').strip_prefix("<v8:Type>")
            && let Some(type_name) = rest.strip_suffix("</v8:Type>")
        {
            attribute_types.push((name.clone(), type_name.to_owned()));
            current = None;
        }
    }
    FormFacts {
        region_end,
        max_id,
        attribute_types,
        has_base_form: base_form < lines.len(),
    }
}

const DYNAMIC_LIST: &str = "cfg:DynamicList";
const VALUE_LIST: &str = "v8:ValueListType";
const VALUE_TREE: &str = "v8:ValueTree";
const SETTINGS_COMPOSER: &str = "dcsset:SettingsComposer";

/// The properties a dynamic-list table always writes, in the order it writes
/// them (between its own properties and its context menu).
const DYNAMIC_LIST_DEFAULTS: [&str; 13] = [
    "<AutoRefresh>false</AutoRefresh>",
    "<AutoRefreshPeriod>60</AutoRefreshPeriod>",
    "<Period>",
    "\t<v8:variant xsi:type=\"v8:StandardPeriodVariant\">Custom</v8:variant>",
    "\t<v8:startDate>0001-01-01T00:00:00</v8:startDate>",
    "\t<v8:endDate>0001-01-01T00:00:00</v8:endDate>",
    "</Period>",
    "<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>",
    "<RestoreCurrentRow>false</RestoreCurrentRow>",
    "<TopLevelParent xsi:nil=\"true\"/>",
    "<ShowRoot>true</ShowRoot>",
    "<AllowRootChoice>false</AllowRootChoice>",
    "<UpdateOnDataChange>Auto</UpdateOnDataChange>",
];

const DYNAMIC_LIST_LAST_DEFAULT: &str =
    "<AllowGettingCurrentRowURL>true</AllowGettingCurrentRowURL>";

struct Upgrade<'a> {
    lines: &'a [&'a str],
    facts: FormFacts,
    next_id: i64,
    out: Vec<String>,
    changed: bool,
    inherited_tables: Option<&'a BTreeMap<String, InheritedFormTable>>,
}

impl<'a> Upgrade<'a> {
    fn take_id(&mut self) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn push_line(&mut self, depth: usize, text: &str) {
        self.out.push(format!("{}{}", "\t".repeat(depth), text));
        self.changed = true;
    }

    fn push_extended_tooltip(&mut self, depth: usize, owner: &str) {
        let id = self.take_id();
        self.push_line(
            depth,
            &format!("<ExtendedTooltip name=\"{owner}РасширеннаяПодсказка\" id=\"{id}\"/>"),
        );
    }

    fn emit_range(&mut self, from: usize, to: usize) {
        let mut index = from;
        while index < to {
            let line = self.lines[index];
            let end = element_end(self.lines, index);
            match start_tag(line) {
                Some(tag) if tag.name == "Table" && !tag.self_closed && end < to => {
                    self.emit_table(index, end);
                    index = end + 1;
                }
                Some(tag) if tag.name == "CommandBar" && tag.self_closed => {
                    // An empty bar is expanded to hold the tooltip.
                    let depth = depth_of(line);
                    let name = attribute(tag.attributes, "name")
                        .unwrap_or_default()
                        .to_owned();
                    let attributes = tag.attributes.to_owned();
                    let indent = "\t".repeat(depth);
                    self.out.push(format!("{indent}<CommandBar{attributes}>"));
                    self.push_extended_tooltip(depth + 1, &name);
                    self.out.push(format!("{indent}</CommandBar>"));
                    index += 1;
                }
                Some(tag) if tag.name == "CommandBar" && end < to => {
                    self.emit_command_bar(index, end);
                    index = end + 1;
                }
                _ => {
                    self.out.push(line.to_owned());
                    index += 1;
                }
            }
        }
    }

    /// The direct children of the element at `start..=end`, as line ranges.
    fn children(&self, start: usize, end: usize) -> Vec<(usize, usize)> {
        let mut children = Vec::new();
        let mut index = start + 1;
        while index < end {
            let child_end = element_end(self.lines, index);
            children.push((index, child_end));
            index = child_end + 1;
        }
        children
    }

    fn emit_command_bar(&mut self, start: usize, end: usize) {
        let depth = depth_of(self.lines[start]);
        let Some(tag) = start_tag(self.lines[start]) else {
            return;
        };
        let name = attribute(tag.attributes, "name")
            .unwrap_or_default()
            .to_owned();
        let children = self.children(start, end);
        let has_tooltip = children
            .iter()
            .any(|(child, _)| element_name(self.lines[*child]) == Some("ExtendedTooltip"));
        self.out.push(self.lines[start].to_owned());
        let mut written = has_tooltip;
        for (child, child_end) in children {
            if !written && element_name(self.lines[child]) == Some("ChildItems") {
                self.push_extended_tooltip(depth + 1, &name);
                written = true;
            }
            self.emit_range(child, child_end + 1);
        }
        if !written {
            self.push_extended_tooltip(depth + 1, &name);
        }
        self.out.push(self.lines[end].to_owned());
    }

    fn emit_table(&mut self, start: usize, end: usize) {
        let depth = depth_of(self.lines[start]);
        let Some(tag) = start_tag(self.lines[start]) else {
            return;
        };
        let name = attribute(tag.attributes, "name")
            .unwrap_or_default()
            .to_owned();
        let children = self.children(start, end);
        let child_names: Vec<&str> = children
            .iter()
            .filter_map(|(child, _)| element_name(self.lines[*child]))
            .collect();
        let data_path = children.iter().find_map(|(child, _)| {
            let text = self.lines[*child].trim_start_matches('\t');
            text.strip_prefix("<DataPath>")?.strip_suffix("</DataPath>")
        });
        // A table over a dynamic list, value list or value tree has no row
        // filter; a dynamic list also writes its refresh and choice settings.
        // The native three-build Coverage CFE and a census of 205 directly
        // bound value-tree tables (173 forms) all omit the nil RowFilter.
        let source_type = data_path
            .and_then(|path| path.split('.').next())
            .and_then(|path| {
                self.facts
                    .attribute_types
                    .iter()
                    .find(|(attribute, _)| attribute == path)
                    .map(|(_, type_name)| type_name.as_str())
            });
        let is_dynamic_list = source_type == Some(DYNAMIC_LIST);
        let supports_row_filter = match data_path {
            None => false,
            Some(path) if path.contains('.') => source_type != Some(SETTINGS_COMPOSER),
            Some(_) => source_type
                .is_some_and(|name| !matches!(name, DYNAMIC_LIST | VALUE_LIST | VALUE_TREE)),
        };
        let needs_row_filter = supports_row_filter && !child_names.contains(&"RowFilter");
        let inherits_live_row_filter = self.inherits_table_binding(&tag, data_path);
        let needs_dynamic_list_defaults = is_dynamic_list && !child_names.contains(&"AutoRefresh");
        let has_tooltip = child_names.contains(&"ExtendedTooltip");
        self.out.push(self.lines[start].to_owned());
        let mut context_menu_seen = false;
        for (child, child_end) in children {
            let child_name = element_name(self.lines[child]).unwrap_or_default();
            match child_name {
                "ContextMenu" if !context_menu_seen => {
                    context_menu_seen = true;
                    if needs_dynamic_list_defaults {
                        for line in DYNAMIC_LIST_DEFAULTS {
                            self.push_line(depth + 1, line);
                        }
                        self.push_line(depth + 1, DYNAMIC_LIST_LAST_DEFAULT);
                    }
                    if needs_row_filter && !inherits_live_row_filter {
                        self.push_line(depth + 1, "<RowFilter xsi:nil=\"true\"/>");
                    }
                    self.emit_range(child, child_end + 1);
                }
                "AutoCommandBar" => {
                    self.emit_range(child, child_end + 1);
                    if !has_tooltip {
                        self.push_extended_tooltip(depth + 1, &name);
                    }
                }
                "SearchStringAddition" | "ViewStatusAddition" | "SearchControlAddition" => {
                    self.emit_addition(child, child_end);
                }
                _ => self.emit_range(child, child_end + 1),
            }
        }
        self.out.push(self.lines[end].to_owned());
    }

    fn inherits_table_binding(&self, tag: &StartTag<'_>, data_path: Option<&str>) -> bool {
        let Some(tables) = self.inherited_tables.filter(|_| self.facts.has_base_form) else {
            return false;
        };
        let Some(table) = attribute(tag.attributes, "id").and_then(|id| tables.get(id)) else {
            return false;
        };
        let name = attribute(tag.attributes, "name")
            .and_then(|name| quick_xml::escape::unescape(name).ok());
        let path = data_path.and_then(|path| quick_xml::escape::unescape(path).ok());
        name.as_deref() == Some(table.name.as_str())
            && path.is_some()
            && path.as_deref() == table.data_path.as_deref()
    }

    fn emit_addition(&mut self, start: usize, end: usize) {
        let depth = depth_of(self.lines[start]);
        let Some(tag) = start_tag(self.lines[start]) else {
            return;
        };
        let name = attribute(tag.attributes, "name")
            .unwrap_or_default()
            .to_owned();
        let children = self.children(start, end);
        let child_names: Vec<&str> = children
            .iter()
            .filter_map(|(child, _)| element_name(self.lines[*child]))
            .collect();
        let needs_items =
            !child_names.contains(&"ContextMenu") && !child_names.contains(&"ExtendedTooltip");
        self.out.push(self.lines[start].to_owned());
        for (child, child_end) in children {
            self.emit_range(child, child_end + 1);
            if needs_items && element_name(self.lines[child]) == Some("AdditionSource") {
                let id = self.take_id();
                self.push_line(
                    depth + 1,
                    &format!("<ContextMenu name=\"{name}КонтекстноеМеню\" id=\"{id}\"/>"),
                );
                self.push_extended_tooltip(depth + 1, &name);
            }
        }
        self.out.push(self.lines[end].to_owned());
    }
}

/// Completes the items of a form saved by an older platform the way the
/// platform does on load; `None` when the form needs nothing.
///
/// * a table without an extended tooltip gets one, and each of its search,
///   view-status and search-control additions gets a context menu and an
///   extended tooltip;
/// * a command bar without an extended tooltip gets one;
/// * a table over a dynamic list gets the list settings. Other tables that
///   can filter their rows get `<RowFilter xsi:nil="true"/>`, except for a
///   live adopted control with the same binding in the main form.
///
/// The ids are taken in document order from the largest item id plus one.
pub(crate) fn upgrade_items(
    xml: &str,
    inherited_tables: Option<&BTreeMap<String, InheritedFormTable>>,
) -> Option<String> {
    let lines: Vec<&str> = xml.split(EOL).collect();
    let facts = form_facts(&lines);
    let region_end = facts.region_end;
    let mut upgrade = Upgrade {
        lines: &lines,
        next_id: facts.max_id + 1,
        facts,
        out: Vec::with_capacity(lines.len() + 16),
        changed: false,
        inherited_tables,
    };
    upgrade.emit_range(0, region_end);
    if !upgrade.changed {
        return None;
    }
    let mut out = upgrade.out;
    out.extend(lines[region_end..].iter().map(|line| (*line).to_owned()));
    Some(out.join(EOL))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crlf(text: &str) -> String {
        text.replace('\n', EOL)
    }

    #[test]
    fn a_command_bar_without_a_tooltip_gets_one() {
        let xml = crlf(
            "<Form>\n\t<ChildItems>\n\t\t<CommandBar name=\"Панель\" id=\"33\">\n\t\t\t<ChildItems>\n\t\t\t\t<Button name=\"Кнопка\" id=\"34\"/>\n\t\t\t</ChildItems>\n\t\t</CommandBar>\n\t</ChildItems>\n\t<Attributes>\n\t</Attributes>\n</Form>",
        );
        let upgraded = upgrade_items(&xml, None).unwrap();
        assert!(upgraded.contains(
            "\t\t\t<ExtendedTooltip name=\"ПанельРасширеннаяПодсказка\" id=\"35\"/>\r\n\t\t\t<ChildItems>"
        ));
    }

    #[test]
    fn a_table_is_completed_in_document_order() {
        let xml = crlf(
            "<Form>\n\t<ChildItems>\n\t\t<Table name=\"Т\" id=\"1\">\n\t\t\t<DataPath>Объект.Строки</DataPath>\n\t\t\t<ContextMenu name=\"ТКонтекстноеМеню\" id=\"2\"/>\n\t\t\t<AutoCommandBar name=\"ТКоманднаяПанель\" id=\"3\"/>\n\t\t\t<SearchStringAddition name=\"ТСтрокаПоиска\" id=\"4\">\n\t\t\t\t<AdditionSource>\n\t\t\t\t\t<Item>Т</Item>\n\t\t\t\t</AdditionSource>\n\t\t\t</SearchStringAddition>\n\t\t</Table>\n\t</ChildItems>\n\t<Attributes>\n\t</Attributes>\n</Form>",
        );
        let upgraded = upgrade_items(&xml, None).unwrap();
        let expected = crlf(
            "\t\t\t<DataPath>Объект.Строки</DataPath>\n\t\t\t<RowFilter xsi:nil=\"true\"/>\n\t\t\t<ContextMenu name=\"ТКонтекстноеМеню\" id=\"2\"/>\n\t\t\t<AutoCommandBar name=\"ТКоманднаяПанель\" id=\"3\"/>\n\t\t\t<ExtendedTooltip name=\"ТРасширеннаяПодсказка\" id=\"5\"/>\n\t\t\t<SearchStringAddition name=\"ТСтрокаПоиска\" id=\"4\">\n\t\t\t\t<AdditionSource>\n\t\t\t\t\t<Item>Т</Item>\n\t\t\t\t</AdditionSource>\n\t\t\t\t<ContextMenu name=\"ТСтрокаПоискаКонтекстноеМеню\" id=\"6\"/>\n\t\t\t\t<ExtendedTooltip name=\"ТСтрокаПоискаРасширеннаяПодсказка\" id=\"7\"/>\n\t\t\t</SearchStringAddition>",
        );
        assert!(upgraded.contains(&expected), "{upgraded}");
    }

    #[test]
    fn row_filter_defaults_depend_on_the_direct_collection_type() {
        for (kind, expected) in [
            ("v8:ValueTable", true),
            (VALUE_TREE, false),
            (VALUE_LIST, false),
        ] {
            let xml = crlf(&format!(
                "<Form>\n\t<ChildItems>\n\t\t<Table name=\"Grid\" id=\"1\">\n\t\t\t<DataPath>Rows</DataPath>\n\t\t\t<ContextMenu name=\"Menu\" id=\"2\"/>\n\t\t\t<AutoCommandBar name=\"Bar\" id=\"3\"/>\n\t\t</Table>\n\t</ChildItems>\n\t<Attributes>\n\t\t<Attribute name=\"Rows\" id=\"1\">\n\t\t\t<Type>\n\t\t\t\t<v8:Type>{kind}</v8:Type>\n\t\t\t</Type>\n\t\t</Attribute>\n\t</Attributes>\n</Form>"
            ));
            let upgraded = upgrade_items(&xml, None).unwrap();
            assert_eq!(
                upgraded.contains("<RowFilter xsi:nil=\"true\"/>"),
                expected,
                "{kind}"
            );
        }
    }

    #[test]
    fn settings_composer_tables_do_not_gain_row_filter() {
        let xml = crlf(
            "<Form>\n\t<ChildItems>\n\t\t<Table name=\"Grid\" id=\"1\">\n\t\t\t<DataPath>Composer.Settings.Filter</DataPath>\n\t\t\t<ContextMenu name=\"Menu\" id=\"2\"/>\n\t\t\t<AutoCommandBar name=\"Bar\" id=\"3\"/>\n\t\t</Table>\n\t</ChildItems>\n\t<Attributes>\n\t\t<Attribute name=\"Composer\" id=\"1\">\n\t\t\t<Type>\n\t\t\t\t<v8:Type>dcsset:SettingsComposer</v8:Type>\n\t\t\t</Type>\n\t\t</Attribute>\n\t</Attributes>\n</Form>",
        );
        let upgraded = upgrade_items(&xml, None).unwrap();
        assert!(!upgraded.contains("<RowFilter"), "{upgraded}");
    }

    #[test]
    fn a_complete_form_is_left_alone() {
        let xml = crlf(
            "<Form>\n\t<ChildItems>\n\t\t<CommandBar name=\"Панель\" id=\"33\">\n\t\t\t<ExtendedTooltip name=\"ПанельРасширеннаяПодсказка\" id=\"35\"/>\n\t\t</CommandBar>\n\t</ChildItems>\n</Form>",
        );
        assert!(upgrade_items(&xml, None).is_none());
    }

    #[test]
    fn live_inherited_row_filter_keeps_only_the_explicit_property() {
        let xml = crlf(concat!(
            "<Form>\n\t<ChildItems>\n\t\t<Table name=\"Grid\" id=\"7\">\n",
            "\t\t\t<DataPath>Object.Goods</DataPath>\n",
            "\t\t\t<ContextMenu name=\"Menu\" id=\"8\"/>\n",
            "\t\t\t<AutoCommandBar name=\"Bar\" id=\"9\"/>\n",
            "\t\t</Table>\n\t</ChildItems>\n\t<BaseForm version=\"2.20\">\n",
            "\t\t<ChildItems>\n\t\t\t<Table name=\"Grid\" id=\"7\">\n",
            "\t\t\t\t<RowFilter xsi:nil=\"true\"/>\n\t\t\t</Table>\n",
            "\t\t</ChildItems>\n\t</BaseForm>\n</Form>",
        ));
        let tables = BTreeMap::from([(
            "7".to_owned(),
            InheritedFormTable {
                name: "Grid".into(),
                data_path: Some("Object.Goods".into()),
                dynamic_list: false,
                excluded_commands: Default::default(),
            },
        )]);
        let live = |xml: &str| {
            let upgraded = upgrade_items(xml, Some(&tables)).unwrap();
            let at = upgraded.find("\t<BaseForm").unwrap();
            assert!(upgraded[at..].contains("<RowFilter xsi:nil=\"true\"/>"));
            upgraded[..at].to_owned()
        };
        assert!(!live(&xml).contains("<RowFilter"));
        assert!(live(&xml.replace("Object.Goods", "Object.Services")).contains("<RowFilter"));
        assert!(
            live(&xml.replace(
                "<Table name=\"Grid\" id=\"7\">",
                "<Table name=\"Other\" id=\"7\">"
            ))
            .contains("<RowFilter")
        );
        let explicit = xml.replace(
            "\t\t\t<ContextMenu",
            "\t\t\t<RowFilter xsi:nil=\"true\"/>\r\n\t\t\t<ContextMenu",
        );
        assert_eq!(live(&explicit).matches("<RowFilter").count(), 1);
    }

    fn check_root(xml: &str, block: &str) -> anyhow::Result<()> {
        let adoption = ibcmd_form_body::adoption_without_base_form(block)?;
        let mut events = ibcmd_form_body::form_body::extract_form_body_events(&[block], None);
        adoption.mark(&mut events, None, &mut [], &mut []);
        super::check_call_types(xml, &adoption)
    }

    #[test]
    fn event_handlers_of_the_form_must_be_written_with_their_call_type() {
        let block = "{1,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,\"Обработчик\",1,0,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,0,1}";
        let written = crlf(
            "<Form>
	<Events>
		<Event name=\"OnCreateAtServer\" callType=\"Before\">Обработчик</Event>
	</Events>
	<Commands>
		<Command name=\"К\" id=\"1\">
			<Action callType=\"Before\">Действие</Action>
		</Command>
	</Commands>
</Form>",
        );
        check_root(&written, block).unwrap();
        // The writer left a call type out: refused, not patched.
        assert!(
            check_root(
                &written.replace(" callType=\"Before\">Обработчик", ">Обработчик"),
                block
            )
            .is_err()
        );
    }

    /// A form with a base form record has its call types written with it.
    #[test]
    fn a_form_with_a_base_form_is_left_to_its_own_writer() {
        let xml = crlf(
            "<Form>
	<Events>
		<Event name=\"OnOpen\">Обработчик</Event>
	</Events>
	<BaseForm version=\"2.20\">
	</BaseForm>
</Form>",
        );
        check_root(&xml, "").unwrap();
    }

    #[test]
    fn no_base_form_uses_native_before_after_and_override_codes() {
        for (call_type, block) in [
            (
                "Before",
                include_str!(
                    "../../../../../tests/fixtures/native-evidence/extension-form-interceptors/before.block.txt"
                ),
            ),
            (
                "After",
                include_str!(
                    "../../../../../tests/fixtures/native-evidence/extension-form-interceptors/after.block.txt"
                ),
            ),
            (
                "Override",
                include_str!(
                    "../../../../../tests/fixtures/native-evidence/extension-form-interceptors/override.block.txt"
                ),
            ),
        ] {
            let xml = |written: &str| {
                crlf(&format!(
                    "<Form>
	<Events>
		<Event name=\"OnCreateAtServer\" callType=\"{written}\">ПриСозданииНаСервере</Event>
	</Events>
</Form>"
                ))
            };
            check_root(&xml(call_type), block.trim()).unwrap();
            let other = if call_type == "Before" {
                "After"
            } else {
                "Before"
            };
            assert!(
                check_root(&xml(other), block.trim()).is_err(),
                "{call_type}"
            );
        }
    }

    #[test]
    fn malformed_and_unknown_stored_interceptors_are_refused() {
        const EVENT: &str = "9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b";
        let xml = r#"<Form><Events><Event name="OnCreateAtServer" callType="Before">Handler</Event><Event name="OnCreateAtServer" callType="ChangeAndValidate">Handler</Event></Events></Form>"#;
        let block = |tail: &str| format!(r#"{{1,{EVENT},"Handler",1,0,{EVENT},{tail}}}"#);
        check_root(xml, &block(r#"0,2,"Handler",3"#)).unwrap();
        for tail in ["4,1", r#"0,2,"Handler",4"#, "0,0", "0,2", "0,1,extra"] {
            assert!(check_root(xml, &block(tail)).is_err(), "{tail}");
        }
        assert!(check_root(xml, "").is_err());
    }

    #[test]
    fn conflicting_xml_is_refused() {
        const EVENT: &str = "9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b";
        let block = format!("{{1,{EVENT},\"Handler\",1,0,{EVENT},0,1}}");
        let xml = "<Form><Events><Event name=\"OnCreateAtServer\" callType=\"After\">Handler</Event></Events></Form>";
        assert!(check_root(xml, &block).is_err());
    }

    #[test]
    fn child_blocks_match_by_owner_and_stored_order() {
        let choice = "1960479b-4d89-4eba-8b39-0aa802020558";
        let clear = "b50dc41b-c15a-4ebe-a17f-d01e51c47de6";
        let first = format!(
            r#"{{2,{choice},"Shared",{clear},"Shared",1,0,{choice},0,2,"Shared",1,{clear},0,1}}"#
        );
        let second = format!(r#"{{1,{choice},"",1,0,{choice},0,2,"Shared",1}}"#);
        let adoption =
            ibcmd_form_body::adoption_without_base_form(&format!("{first}{second}")).unwrap();
        for (owner, block) in [("A", first), ("B", second)] {
            let mut events =
                ibcmd_form_body::form_body::parse_form_child_item_event_fields(&[&block], true);
            adoption.mark_events(owner, &mut events);
        }
        let before = r#"<Event name="StartChoice" callType="Before">Shared</Event>"#;
        let after = before.replace("Before", "After");
        let clearing = before.replace("StartChoice", "Clearing");
        let xml = |a: &str, b: &str| {
            format!(
                r#"<Form><InputField name="A"><Events>{a}</Events></InputField><InputField name="B"><Events>{b}</Events></InputField></Form>"#
            )
        };
        let both = format!("{before}{after}{clearing}");
        check_call_types(&xml(&both, &after), &adoption).unwrap();
        assert!(check_call_types(&xml(&after, &both), &adoption).is_err());
        for bad in [
            format!("{before}{clearing}"),
            format!("{before}{before}{clearing}"),
            format!("{after}{before}{clearing}"),
        ] {
            assert!(check_call_types(&xml(&bad, &after), &adoption).is_err());
        }
    }

    #[test]
    fn shared_before_on_two_field_events_needs_no_base_form() {
        let a = "1960479b-4d89-4eba-8b39-0aa802020558";
        let b = "b50dc41b-c15a-4ebe-a17f-d01e51c47de6";
        let block = format!(r#"{{2,{a},"Shared",{b},"Shared",1,0,{a},0,1,{b},0,1}}"#);
        let adoption = ibcmd_form_body::adoption_without_base_form(&block).unwrap();
        let mut events =
            ibcmd_form_body::form_body::parse_form_child_item_event_fields(&[&block], true);
        adoption.mark_events("A", &mut events);
        let xml = r#"<Form><InputField name="A"><Events><Event name="StartChoice" callType="Before">Shared</Event><Event name="Clearing" callType="Before">Shared</Event></Events></InputField></Form>"#;
        check_call_types(xml, &adoption).unwrap();
        assert!(check_call_types(&xml.replace("Before", "After"), &adoption).is_err());
    }

    #[test]
    fn filtered_model_cannot_hide_a_stored_pages_handler() {
        let id = "526c501f-ed3f-4db4-8731-fd0324707501";
        let block = format!(r#"{{1,{id},"Keep",1,0,{id},0,2,"",0}}"#);
        let adoption = ibcmd_form_body::adoption_without_base_form(&block).unwrap();
        adoption.mark_events("Pages", &mut []);
        assert!(check_call_types("<Form/>", &adoption).is_err());
    }

    #[test]
    fn cleared_later_binding_leaves_only_the_primary() {
        let id = "fe115cc8-9e33-4684-a166-bd5136fe7a9f";
        let cleared = format!(r#"{{1,{id},"Shared",1,0,{id},0,2,"",0}}"#);
        assert_eq!(
            ibcmd_form_body::parse_form_event_block(&cleared)
                .unwrap()
                .len(),
            1
        );
        let adoption = ibcmd_form_body::adoption_without_base_form(&cleared).unwrap();
        let mut events =
            ibcmd_form_body::form_body::parse_form_child_item_event_fields(&[&cleared], true);
        adoption.mark_events("A", &mut events);
        check_call_types(r#"<Form><InputField name="A"><Events><Event name="OnChange" callType="Before">Shared</Event></Events></InputField></Form>"#, &adoption).unwrap();
    }

    #[test]
    fn one_handler_can_have_different_call_types_for_two_events() {
        let layout =
            "{2,OnOpen,\"Shared\",BeforeClose,\"\",1,0,OnOpen,0,1,BeforeClose,0,2,\"Shared\",1}";
        let xml = "<Form><Events><Event name=\"OnOpen\" callType=\"Before\">Shared</Event><Event name=\"BeforeClose\" callType=\"After\">Shared</Event></Events><Commands><Command><Action callType=\"Before\">Run</Action></Command></Commands></Form>";
        check_root(xml, layout).unwrap();
        let swapped = xml.replace("callType=\"After\"", "callType=\"Before\"");
        assert!(check_root(&swapped, layout).is_err());
    }
}
