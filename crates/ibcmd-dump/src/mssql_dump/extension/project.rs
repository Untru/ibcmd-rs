//! Reduces the ordinary converters' print of an adopted object to what the
//! platform writes for it.
//!
//! The ordinary converters print an object as if it were the extension's own:
//! every property of its kind. The platform prints an adopted object with
//! `ObjectBelonging`, `Name`, `Comment`, `ExtendedConfigurationObject` when its
//! property is controlled, and only the properties the object's header
//! lists (see the module documentation of the parent module); the blocks
//! (modules, forms, rights, command interfaces) an extension overrides appear
//! as `xr:PropertyState` under `InternalInfo`.
//!
//! The converters write one element per line, indented with tabs, and an
//! element with children closes on a line of its own at the indentation of its
//! opening line. The projection edits that line structure and copies every
//! other byte through.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow, bail};
use ibcmd_format_schema::extension_properties::{
    CHECKED_MANUAL_STATE, EXTENDED_OBJECT_PREDECESSOR,
    action_on_configuration_extension_change_error_xml_line,
    action_on_configuration_object_missing_xml_line, checked_block, checked_common_form_link,
    checked_default_form, common_form_body, is_check_state, is_form_element,
    is_manual_check_property, is_template_type_element, is_xml_2_22_document, meaning_for_state,
    state_order_key,
};

use super::properties::{
    Meaning, allows_uncontrolled_property, always_printed_states, suppresses_empty_extended_state,
};
use super::{
    AdoptedHeader, ExtensionContext, STATE_EXTENDED, STATE_NOT_CONTROLLED, STATE_NOTIFY,
    STATE_RECORDED,
};

/// The projected text of `xml`, or `xml` itself when it holds no adopted
/// object.
pub(crate) fn project_object_xml(xml: &str, context: &ExtensionContext) -> Result<String> {
    let xml_2_22 = is_xml_2_22_document(xml);
    let lines: Vec<&str> = xml.split("\r\n").collect();
    let projector = Projector {
        lines,
        context,
        xml_2_22,
        adopted_seen: std::cell::Cell::new(0),
    };
    let mut output = Vec::with_capacity(projector.lines.len() + 16);
    projector.emit_range(0, projector.lines.len(), &mut output)?;
    if projector.adopted_seen.get() == 0 {
        return Ok(xml.to_owned());
    }
    Ok(output.join("\r\n"))
}

struct Projector<'a> {
    lines: Vec<&'a str>,
    context: &'a ExtensionContext,
    xml_2_22: bool,
    adopted_seen: std::cell::Cell<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineKind {
    Close,
    Declaration,
    SelfClosing,
    /// `<Tag ...>` and nothing else: children follow.
    Open,
    /// `<Tag>text</Tag>`.
    Leaf,
    /// `<Tag>text` with the text continuing on the next lines.
    LeafOpen,
    Text,
}

fn indent_of(line: &str) -> usize {
    line.bytes().take_while(|byte| *byte == b'\t').count()
}

fn classify(line: &str) -> LineKind {
    let text = line.trim_start_matches('\t');
    if text.starts_with("</") {
        return LineKind::Close;
    }
    if text.starts_with("<?") || text.starts_with("\u{feff}<?") {
        return LineKind::Declaration;
    }
    if !text.starts_with('<') {
        return LineKind::Text;
    }
    let Some(tag_end) = start_tag_end(text) else {
        return LineKind::Text;
    };
    let open_tag = &text[..=tag_end];
    let rest = &text[tag_end + 1..];
    if open_tag.ends_with("/>") {
        LineKind::SelfClosing
    } else if rest.is_empty() {
        LineKind::Open
    } else if rest.contains("</") {
        LineKind::Leaf
    } else {
        LineKind::LeafOpen
    }
}

/// The index of the `>` that ends the start tag at the beginning of `text`.
fn start_tag_end(text: &str) -> Option<usize> {
    let mut quote = None::<u8>;
    for (index, byte) in text.bytes().enumerate() {
        match (quote, byte) {
            (Some(open), byte) if byte == open => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(byte),
            (None, b'>') => return Some(index),
            _ => {}
        }
    }
    None
}

/// `Tag` of `<Tag ...>` / `<prefix:Tag ...>` (the name as written).
fn tag_name(line: &str) -> &str {
    let text = line.trim_start_matches('\t');
    let text = text.strip_prefix('<').unwrap_or(text);
    let end = text
        .find(|character: char| character.is_whitespace() || matches!(character, '>' | '/'))
        .unwrap_or(text.len());
    &text[..end]
}

fn attribute<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!(" {name}=\"");
    let start = line.find(&needle)? + needle.len();
    let end = line[start..].find('"')? + start;
    Some(&line[start..end])
}

impl Projector<'_> {
    /// The index of the last line of the element that opens on line `start`.
    fn element_end(&self, start: usize) -> Result<usize> {
        let line = self.lines[start];
        match classify(line) {
            LineKind::SelfClosing | LineKind::Leaf => Ok(start),
            LineKind::Open => {
                let indent = indent_of(line);
                (start + 1..self.lines.len())
                    .find(|&index| {
                        indent_of(self.lines[index]) == indent
                            && self.lines[index].trim_start_matches('\t').starts_with("</")
                    })
                    .ok_or_else(|| anyhow!("element on line {} never closes", start + 1))
            }
            LineKind::LeafOpen => {
                let closing = format!("</{}>", tag_name(line));
                (start + 1..self.lines.len())
                    .find(|&index| self.lines[index].ends_with(&closing))
                    .ok_or_else(|| anyhow!("text element on line {} never closes", start + 1))
            }
            other => bail!("line {} is not an element start: {other:?}", start + 1),
        }
    }

    fn emit_range(&self, from: usize, to: usize, output: &mut Vec<String>) -> Result<()> {
        let mut index = from;
        while index < to {
            let line = self.lines[index];
            match classify(line) {
                LineKind::Open | LineKind::LeafOpen => {
                    let end = self.element_end(index)?;
                    self.emit_element(index, end, output)?;
                    index = end + 1;
                }
                _ => {
                    output.push(line.to_owned());
                    index += 1;
                }
            }
        }
        Ok(())
    }

    fn emit_element(&self, start: usize, end: usize, output: &mut Vec<String>) -> Result<()> {
        let open = self.lines[start];
        if classify(open) == LineKind::LeafOpen {
            output.extend(
                self.lines[start..=end]
                    .iter()
                    .map(|line| (*line).to_owned()),
            );
            return Ok(());
        }
        if let Some(header) = attribute(open, "uuid").and_then(|uuid| self.context.adopted(uuid)) {
            return self.emit_adopted(header, start, end, output);
        }
        output.push(open.to_owned());
        self.emit_range(start + 1, end, output)?;
        output.push(self.lines[end].to_owned());
        Ok(())
    }

    fn emit_adopted(
        &self,
        header: &AdoptedHeader,
        start: usize,
        end: usize,
        output: &mut Vec<String>,
    ) -> Result<()> {
        self.adopted_seen.set(self.adopted_seen.get() + 1);
        let open = self.lines[start];
        let element = tag_name(open).to_owned();
        let indent = indent_of(open);
        let pad = |depth: usize| "\t".repeat(indent + depth);

        // The element's direct children.
        let mut children = Vec::new();
        let mut index = start + 1;
        while index < end {
            let line = self.lines[index];
            if indent_of(line) != indent + 1
                || !matches!(
                    classify(line),
                    LineKind::Open | LineKind::SelfClosing | LineKind::Leaf | LineKind::LeafOpen
                )
            {
                bail!(
                    "adopted {element} {}: unexpected line {} inside the element",
                    header.uuid,
                    index + 1
                );
            }
            let child_end = self.element_end(index)?;
            children.push((tag_name(line).to_owned(), index, child_end));
            index = child_end + 1;
        }

        let properties = children
            .iter()
            .find(|(tag, _, _)| tag == "Properties")
            .ok_or_else(|| anyhow!("adopted {element} {} has no Properties", header.uuid))?;

        // What the header lists.
        let mut printed = BTreeSet::<&'static str>::new();
        let mut states = Vec::<(&'static str, &'static str)>::new();
        // Property -> (added value as stored, whether the row's own value is
        // kept beside it as the check value).
        let mut multi_values = BTreeMap::<&'static str, (String, bool)>::new();
        let mut extended_object = false;
        for (guid, state) in &header.properties {
            if *state == STATE_NOT_CONTROLLED {
                // MdExtensionObjectWriter.isCheckedOrExtended excludes None for
                // controlled properties, multi-state properties,
                // ExtendedConfigurationObject, and adopted Template blocks
                // whose body is not overridden. It neither overrides the base
                // value nor contributes an xr:PropertyState or
                // ExtendedConfigurationObject to this object.
                if !allows_uncontrolled_property(&element, guid) {
                    bail!(
                        "adopted {element} {}: unexpected uncontrolled property {guid}",
                        header.uuid
                    );
                }
                continue;
            }
            let meaning = meaning_for_state(&element, guid, *state).ok_or_else(|| {
                anyhow!(
                    "adopted {element} {} lists property {guid}, which the extension export does not know in state {state}",
                    header.uuid
                )
            })?;
            if let Meaning::Block(name) = meaning
                && common_form_body(&element, name)
                && let Some(label) = header.common_form_block(guid, *state)
            {
                states.push((name, label));
                continue;
            }
            if *state == STATE_NOTIFY {
                match meaning {
                    Meaning::Property("Source") if element == "EventSubscription" => {
                        states.push(("Source", "Notify"));
                    }
                    Meaning::PropertyWithState(name) => {
                        printed.insert(name);
                        states.push((name, "Notify"));
                    }
                    Meaning::Block(name) if checked_block(&element, meaning) => {
                        states.push((name, "Notify"));
                    }
                    Meaning::ExtendedObject
                        if ibcmd_schema::extension_extended_object_notify_supported(&element) =>
                    {
                        extended_object = true;
                        states.push(("ExtendedConfigurationObject", "Notify"));
                    }
                    _ => bail!(
                        "adopted {element} {}: unexpected Notify state for {guid}",
                        header.uuid
                    ),
                }
                continue;
            }
            match meaning {
                Meaning::ExtendedObject => {
                    extended_object = true;
                    if self.xml_2_22
                        && checked_common_form_link(&element, meaning)
                        && *state == STATE_RECORDED
                        && header.checks_manually(guid)
                    {
                        states.push(("ExtendedConfigurationObject", CHECKED_MANUAL_STATE));
                    }
                }
                Meaning::Property(name) | Meaning::PropertyWithState(name) => {
                    printed.insert(name);
                    if self.xml_2_22 && header.checks_manually(guid) && *state == STATE_RECORDED {
                        states.push((name, CHECKED_MANUAL_STATE));
                    } else if matches!(meaning, Meaning::PropertyWithState(_))
                        && *state == STATE_EXTENDED
                    {
                        let empty_controlled_default =
                            suppresses_empty_extended_state(&element, name)
                                && self.lines[properties.1 + 1..properties.2]
                                    .iter()
                                    .any(|line| {
                                        indent_of(line) == indent + 2
                                            && classify(line) == LineKind::SelfClosing
                                            && tag_name(line) == name
                                    });
                        if !empty_controlled_default {
                            states.push((name, "Extended"));
                        }
                    }
                }
                Meaning::Block(name) => {
                    if self.xml_2_22
                        && *state == STATE_RECORDED
                        && header.checks_manually(guid)
                        && checked_block(&element, meaning)
                    {
                        states.push((name, CHECKED_MANUAL_STATE));
                    } else if *state == STATE_EXTENDED {
                        states.push((name, "Extended"));
                    }
                }
                Meaning::Hidden(_) => {}
                Meaning::Group(name) => {
                    bail!(
                        "adopted {element} {}: the property group {name} is only known on the root",
                        header.uuid
                    );
                }
                Meaning::Multi(name) => {
                    let added = header
                        .added_values
                        .iter()
                        .find(|(added, _, _)| added == guid);
                    let manual = self.xml_2_22
                        && header.checks_manually(guid)
                        && is_manual_check_property(meaning);
                    match added {
                        // The extension adds to the value: it keeps the value
                        // it was made against beside the addition unless the
                        // property is extended outright (state 3).
                        Some((_, _, value)) => {
                            multi_values.insert(name, (value.clone(), *state != STATE_EXTENDED));
                            states.push((
                                name,
                                if manual {
                                    CHECKED_MANUAL_STATE
                                } else {
                                    "MultiState"
                                },
                            ));
                        }
                        None if manual => states.push((name, CHECKED_MANUAL_STATE)),
                        None if *state == STATE_EXTENDED => bail!(
                            "adopted {element} {}: {name} is extended but the header holds no added value",
                            header.uuid
                        ),
                        None => {}
                    }
                    printed.insert(name);
                }
            }
        }
        if self.xml_2_22 && !header.manual_checks_complete(&element, &states) {
            bail!(
                "adopted {element} {}: cannot project all CheckedManual properties",
                header.uuid
            );
        }
        // The stored UUID still identifies the base for inherited metadata.
        // MdExtensionObjectWriter.isEnabledExtendedConfigurationObjectProperty
        // gates the XML member on its property entry, not on that lookup key.
        if extended_object && header.extended_object.is_none() {
            bail!(
                "adopted {element} {}: ExtendedConfigurationObject and its property entry disagree",
                header.uuid
            );
        }
        for &(name, state) in always_printed_states(&element) {
            if !states.iter().any(|(existing, _)| *existing == name) {
                states.push((name, state));
            }
        }
        // Checked values follow the direct Designer properties. Predefined
        // precedes the first default form. Modules have no value element and
        // keep their schema order even when they themselves carry checks.
        let mut order = BTreeMap::new();
        if states.len() > 1 && states.iter().any(|(_, state)| is_check_state(state)) {
            let mut index = properties.1 + 1;
            while index < properties.2 {
                let tag = tag_name(self.lines[index]);
                order.insert(tag, index);
                if tag == EXTENDED_OBJECT_PREDECESSOR {
                    order.insert(
                        ibcmd_format_schema::md_object::EXTENDED_OBJECT_FIELD
                            .xml
                            .tag,
                        index,
                    );
                }
                if checked_default_form(&element, tag) {
                    let first_form = *order.entry("Predefined").or_insert(index);
                    order.insert(tag, first_form);
                }
                index = self.element_end(index)? + 1;
            }
        }
        states.sort_by_key(|(name, state)| {
            let position = order.get(*name).copied().unwrap_or(usize::MAX);
            (position, state_order_key(&element, name, state))
        });

        // Validate the V4 manual list against the stored checks first.
        // Designer always renders the controlled CommonForm body as Extended.
        for (name, state) in &mut states {
            if common_form_body(&element, name) {
                *state = "Extended";
            }
        }

        output.push(open.to_owned());
        let internal = children.iter().find(|(tag, _, _)| tag == "InternalInfo");

        // InternalInfo comes first; states follow whatever it already holds.
        match internal {
            Some(&(_, s, e)) if classify(self.lines[s]) == LineKind::SelfClosing => {
                debug_assert_eq!(s, e);
                self.push_internal_info(&pad(1), &[], &states, output);
            }
            Some(&(_, s, e)) => {
                output.push(self.lines[s].to_owned());
                self.emit_range(s + 1, e, output)?;
                for (name, state) in &states {
                    push_property_state(&pad(2), name, state, output);
                }
                output.push(self.lines[e].to_owned());
            }
            None => self.push_internal_info(&pad(1), &[], &states, output),
        }

        // Properties.
        let (_, properties_start, properties_end) = *properties;
        output.push(self.lines[properties_start].to_owned());
        output.push(format!(
            "{}<ObjectBelonging>Adopted</ObjectBelonging>",
            pad(2)
        ));
        let mut seen = BTreeSet::<String>::new();
        let mut missing_action_written = false;
        let mut index = properties_start + 1;
        while index < properties_end {
            let line = self.lines[index];
            let child_end = self.element_end(index)?;
            let tag = tag_name(line);
            let keep = match tag {
                "ObjectBelonging" => false,
                "Name" | "Comment" => true,
                other => {
                    printed.iter().any(|name| *name == other)
                        || always_printed(&element).contains(&other)
                }
            };
            if keep {
                seen.insert(tag.to_owned());
                match multi_values.get(tag) {
                    Some((value, with_check)) => {
                        // The ordinary converter prints the row's checked type.
                        // Keep its complete type/qualifier body separately from
                        // the type list the adoption header adds. The header's
                        // Recorded/Extended state decides whether to keep it,
                        // including an empty checked type of a DefinedType.
                        let with_check = *with_check;
                        let checked = if child_end > index {
                            &self.lines[index + 1..child_end]
                        } else {
                            &[]
                        };
                        output.extend(self.render_extended(
                            tag,
                            value,
                            &pad(2),
                            with_check,
                            checked,
                        )?);
                    }
                    None if classify(line) == LineKind::Open
                        && child_end == index + 1
                        && line.trim_start_matches('\t') == format!("<{tag}>") =>
                    {
                        // An element without content is written empty.
                        output.push(format!("{}<{tag}/>", pad(2)));
                    }
                    None => {
                        for copied in index..=child_end {
                            output.push(self.lines[copied].to_owned());
                        }
                    }
                }
            }
            if tag == EXTENDED_OBJECT_PREDECESSOR
                && extended_object
                && let Some(base) = header.extended_object.as_deref()
            {
                output.push(format!(
                    "{}<ExtendedConfigurationObject>{base}</ExtendedConfigurationObject>",
                    pad(2)
                ));
                if self.xml_2_22 {
                    output.push(action_on_configuration_object_missing_xml_line(
                        &pad(2),
                        header.action_on_configuration_object_missing,
                    ));
                    missing_action_written = true;
                    if is_form_element(&element) {
                        output.push(action_on_configuration_extension_change_error_xml_line(
                            &pad(2),
                            header
                                .action_on_configuration_extension_change_error
                                .unwrap_or_default(),
                        ));
                    }
                }
            } else if tag == EXTENDED_OBJECT_PREDECESSOR && self.xml_2_22 && !missing_action_written
            {
                output.push(action_on_configuration_object_missing_xml_line(
                    &pad(2),
                    header.action_on_configuration_object_missing,
                ));
                missing_action_written = true;
                if is_form_element(&element) {
                    output.push(action_on_configuration_extension_change_error_xml_line(
                        &pad(2),
                        header
                            .action_on_configuration_extension_change_error
                            .unwrap_or_default(),
                    ));
                }
            }
            if self.xml_2_22 && is_template_type_element(&element, tag) {
                output.push(action_on_configuration_extension_change_error_xml_line(
                    &pad(2),
                    header
                        .action_on_configuration_extension_change_error
                        .unwrap_or_default(),
                ));
            }
            index = child_end + 1;
        }
        for name in &printed {
            if !seen.contains(*name) {
                bail!(
                    "adopted {element} {}: the header lists {name} but the converter printed none",
                    header.uuid
                );
            }
        }
        // A subsystem lists the extension's objects it holds, empty when none.
        if element == "Subsystem" && !seen.contains("Content") {
            output.push(format!("{}<Content/>", pad(2)));
        }
        output.push(self.lines[properties_end].to_owned());

        // Everything else (ChildObjects, ...) as it is, adopted children
        // projected in turn.
        for (tag, child_start, child_end) in &children {
            if tag == "InternalInfo" || tag == "Properties" {
                continue;
            }
            self.emit_range(*child_start, *child_end + 1, output)?;
        }
        if prints_empty_child_objects(&element)
            && !children.iter().any(|(tag, _, _)| tag == "ChildObjects")
        {
            output.push(format!("{}<ChildObjects/>", pad(1)));
        }
        output.push(self.lines[end].to_owned());
        Ok(())
    }

    /// An `xr:ExtendedProperty` holding the type list an extension adds to a
    /// type-valued property of an adopted object.
    fn render_extended(
        &self,
        name: &str,
        value: &str,
        pad: &str,
        with_check: bool,
        checked: &[&str],
    ) -> Result<Vec<String>> {
        const TYPE_DESCRIPTION_CLASS: &str = "f5c65050-3bbb-11d5-b988-0050bae0a95d";
        let indexes = self
            .context
            .indexes()
            .ok_or_else(|| anyhow!("the reference indexes of the export are not available"))?;
        let typed = crate::mssql_dump::split_1c_braced_fields(value, 0)
            .ok_or_else(|| anyhow!("the added value of {name} is not a braced value"))?;
        if typed.len() != 3
            || typed[0].trim() != "\"#\""
            || typed[1].trim() != TYPE_DESCRIPTION_CLASS
        {
            bail!("the added value of {name} is not a type description");
        }
        let types = crate::mssql_dump::parse_command_parameter_type_pattern(
            typed[2].trim(),
            &indexes.type_index,
        )
        .ok_or_else(|| anyhow!("the added type list of {name} cannot be read"))?;
        let body = crate::mssql_dump::format_type_description_value_types_xml(
            &types,
            &format!("{pad}\t\t"),
        );
        let mut lines = vec![format!("{pad}<{name} xsi:type=\"xr:ExtendedProperty\">")];
        if with_check {
            if checked.is_empty() {
                lines.push(format!(
                    "{pad}\t<xr:CheckValue xsi:type=\"v8:TypeDescription\"/>"
                ));
            } else {
                lines.push(format!(
                    "{pad}\t<xr:CheckValue xsi:type=\"v8:TypeDescription\">"
                ));
                lines.extend(checked.iter().map(|line| format!("\t{line}")));
                lines.push(format!("{pad}\t</xr:CheckValue>"));
            }
        }
        lines.push(format!(
            "{pad}\t<xr:ExtendValue xsi:type=\"v8:TypeDescription\">"
        ));
        lines.extend(
            body.split("\r\n")
                .filter(|line| !line.is_empty())
                .map(str::to_owned),
        );
        lines.push(format!("{pad}\t</xr:ExtendValue>"));
        lines.push(format!("{pad}</{name}>"));
        Ok(lines)
    }

    /// `<InternalInfo/>`, or an `InternalInfo` holding `body` and the states.
    fn push_internal_info(
        &self,
        pad: &str,
        body: &[String],
        states: &[(&str, &str)],
        output: &mut Vec<String>,
    ) {
        if body.is_empty() && states.is_empty() {
            output.push(format!("{pad}<InternalInfo/>"));
            return;
        }
        output.push(format!("{pad}<InternalInfo>"));
        output.extend(body.iter().cloned());
        let inner = format!("{pad}\t");
        for (name, state) in states {
            push_property_state(&inner, name, state, output);
        }
        output.push(format!("{pad}</InternalInfo>"));
    }
}

/// Properties the platform prints for every adopted object of a kind, beside
/// the ones its header lists.
fn always_printed(element: &str) -> &'static [&'static str] {
    ibcmd_format_schema::extension_properties::always_printed_properties(element)
}

/// Whether an adopted object of this kind prints `<ChildObjects/>` when it
/// has no children: the registers do (`external/adopted/props_*`).
fn prints_empty_child_objects(element: &str) -> bool {
    matches!(element, "InformationRegister" | "AccumulationRegister")
}

fn push_property_state(pad: &str, name: &str, state: &str, output: &mut Vec<String>) {
    output.push(format!("{pad}<xr:PropertyState>"));
    output.push(format!("{pad}\t<xr:Property>{name}</xr:Property>"));
    output.push(format!("{pad}\t<xr:State>{state}</xr:State>"));
    output.push(format!("{pad}</xr:PropertyState>"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mssql_dump::extension::{
        ActionOnConfigurationExtensionChangeError, ActionOnConfigurationObjectMissing,
    };

    fn context(header: AdoptedHeader) -> ExtensionContext {
        ExtensionContext::new([header])
    }

    fn module_header() -> AdoptedHeader {
        AdoptedHeader {
            uuid: "eb50ccde-ac43-46b8-a693-56b559ca323a".to_owned(),
            properties: vec![
                ("9595ddd6-e72c-47ad-a156-672db811628c".to_owned(), 2),
                ("d5963243-262e-4398-b4d7-fb16d06484f6".to_owned(), 3),
                ("6275a02e-96f0-4347-975a-2d661e6a0675".to_owned(), 2),
            ],
            extended_object: Some("640d7486-8abd-40aa-a244-2ed899b7225a".to_owned()),
            added_values: Vec::new(),
            ..Default::default()
        }
    }

    const MODULE_XML: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<MetaDataObject version=\"2.20\">\r\n\t<CommonModule uuid=\"eb50ccde-ac43-46b8-a693-56b559ca323a\">\r\n\t\t<Properties>\r\n\t\t\t<Name>M</Name>\r\n\t\t\t<Synonym/>\r\n\t\t\t<Comment/>\r\n\t\t\t<Global>false</Global>\r\n\t\t\t<Server>true</Server>\r\n\t\t\t<Privileged>false</Privileged>\r\n\t\t</Properties>\r\n\t</CommonModule>\r\n</MetaDataObject>";

    #[test]
    fn an_adopted_object_keeps_only_what_its_header_lists() {
        let projected = project_object_xml(MODULE_XML, &context(module_header())).unwrap();
        assert_eq!(
            projected,
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n<MetaDataObject version=\"2.20\">\r\n\t<CommonModule uuid=\"eb50ccde-ac43-46b8-a693-56b559ca323a\">\r\n\t\t<InternalInfo>\r\n\t\t\t<xr:PropertyState>\r\n\t\t\t\t<xr:Property>Module</xr:Property>\r\n\t\t\t\t<xr:State>Extended</xr:State>\r\n\t\t\t</xr:PropertyState>\r\n\t\t</InternalInfo>\r\n\t\t<Properties>\r\n\t\t\t<ObjectBelonging>Adopted</ObjectBelonging>\r\n\t\t\t<Name>M</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<ExtendedConfigurationObject>640d7486-8abd-40aa-a244-2ed899b7225a</ExtendedConfigurationObject>\r\n\t\t\t<Server>true</Server>\r\n\t\t</Properties>\r\n\t</CommonModule>\r\n</MetaDataObject>"
        );
    }

    #[test]
    fn uncontrolled_return_values_reuse_is_not_exported_as_checked() {
        const REUSE: &str = "07ddee68-6fc0-4b88-9616-7792446d12b8";
        let header = module_header();
        let id = &header.uuid;
        let base = header.extended_object.as_deref().unwrap();
        let xml = MODULE_XML.replace(
            "\t\t</Properties>",
            "\t\t\t<ReturnValuesReuse>DontUse</ReturnValuesReuse>\r\n\t\t</Properties>",
        );
        let parse = |guid, state| {
            super::super::adopted_header_from_fields(
                id,
                &["1", "2", EXTENDED_OBJECT.0, "2", guid, state, base, "0"],
                ibcmd_format_schema::md_object::MdHeaderRevision::V3,
            )
        };
        let project = |guid, state| project_object_xml(&xml, &context(parse(guid, state)?));
        let inherited = project(REUSE, "0").unwrap();
        assert!(inherited.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
        assert!(inherited.contains(base));
        assert!(!inherited.contains("ReturnValuesReuse"));
        assert!(
            project(REUSE, "2")
                .unwrap()
                .contains("<ReturnValuesReuse>DontUse</ReturnValuesReuse>")
        );
        assert!(project(REUSE, "7").is_err());
        assert!(project("00000000-1111-2222-3333-444444444444", "0").is_err());
        assert!(project("d5963243-262e-4398-b4d7-fb16d06484f6", "0").is_err());
        let conflict = |fields: &[&str]| {
            super::super::adopted_header_from_fields(
                id,
                fields,
                ibcmd_format_schema::md_object::MdHeaderRevision::V3,
            )
        };
        assert!(conflict(&["1", "2", REUSE, "0", REUSE, "2", base, "0"]).is_err());
        assert!(conflict(&["1", "1", REUSE, "0", base, "1", REUSE, "3", "1"]).is_err());
    }

    #[test]
    fn extended_module_synonym_state_precedes_module_state() {
        let mut header = module_header();
        header.properties.push((
            "cf4abea3-37b2-11d4-940f-008048da11f9".to_owned(),
            STATE_EXTENDED,
        ));
        let projected = project_object_xml(MODULE_XML, &context(header)).unwrap();
        let expected = concat!(
            "<xr:Property>Synonym</xr:Property>\r\n",
            "\t\t\t\t<xr:State>Extended</xr:State>\r\n",
            "\t\t\t</xr:PropertyState>\r\n",
            "\t\t\t<xr:PropertyState>\r\n",
            "\t\t\t\t<xr:Property>Module</xr:Property>",
        );
        assert!(projected.contains(expected));
        assert!(projected.contains("<Synonym/>"));
    }

    fn header(uuid: &str, properties: &[(&str, u8)]) -> AdoptedHeader {
        AdoptedHeader {
            uuid: uuid.to_owned(),
            properties: properties
                .iter()
                .map(|(guid, state)| ((*guid).to_owned(), *state))
                .collect(),
            extended_object: Some("640d7486-8abd-40aa-a244-2ed899b7225a".to_owned()),
            added_values: Vec::new(),
            ..Default::default()
        }
    }

    const EXTENDED_OBJECT: (&str, u8) = ("9595ddd6-e72c-47ad-a156-672db811628c", 2);

    #[test]
    fn adopted_template_state_and_base_are_projected_from_the_storage_tail() {
        let id = "81390000-0000-4000-8000-000000000003";
        let base = "640d7486-8abd-40aa-a244-2ed899b7225a";
        let template = include_str!(
            "../../../../../tests/fixtures/1c-fixtures/tools/coverage/trial_inputs/reports/1115-template.txt"
        ).trim();
        let adopted = super::super::adopted_header_from_fields(
            id,
            &["1", "2", EXTENDED_OBJECT.0, "2", template, "3", base, "0"],
            ibcmd_format_schema::md_object::MdHeaderRevision::V3,
        )
        .unwrap();
        let xml = format!(
            "<MetaDataObject>\r\n\t<Template uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>Sheet</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<TemplateType>SpreadsheetDocument</TemplateType>\r\n\t\t</Properties>\r\n\t</Template>\r\n</MetaDataObject>"
        );
        let projected = project_object_xml(&xml, &context(adopted.clone())).unwrap();
        assert!(projected.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
        assert!(projected.contains(&format!(
            "<ExtendedConfigurationObject>{base}</ExtendedConfigurationObject>"
        )));
        assert!(projected.contains("<xr:Property>Template</xr:Property>"));
        assert!(projected.contains("<xr:State>Extended</xr:State>"));
        let xml_222 = xml.replace("<MetaDataObject>", "<MetaDataObject version=\"2.22\">");
        let nested = project_object_xml(&xml_222, &context(adopted.clone())).unwrap();
        assert!(nested.contains("<ActionOnConfigurationObjectMissing>Auto"));
        assert!(!nested.contains("ActionOnConfigurationExtensionChangeError"));
        assert!(
            project_object_xml(&xml.replace("Template", "Document"), &context(adopted)).is_err()
        );
    }

    #[test]
    fn adopted_service_modules_get_a_state_and_keep_their_mapping() {
        const MODULE: &str = "d5963243-262e-4398-b4d7-fb16d06484f6";
        for kind in ["HTTPService", "WebService"] {
            let id = "81390000-0000-4000-8000-000000000003";
            let xml = format!(
                "<MetaDataObject>\r\n\t<{kind} uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>Service</Name>\r\n\t\t\t<Comment/>\r\n\t\t</Properties>\r\n\t</{kind}>\r\n</MetaDataObject>"
            );
            let plain = header(id, &[EXTENDED_OBJECT]);
            let before = project_object_xml(&xml, &context(plain)).unwrap();
            assert!(!before.contains("<xr:Property>Module</xr:Property>"));
            let adopted = header(id, &[EXTENDED_OBJECT, (MODULE, STATE_EXTENDED)]);
            let projected = project_object_xml(&xml, &context(adopted)).unwrap();
            assert!(projected.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
            assert!(projected.contains("<ExtendedConfigurationObject>640d7486-8abd-40aa-a244-2ed899b7225a</ExtendedConfigurationObject>"));
            assert!(projected.contains(
                "<xr:Property>Module</xr:Property>\r\n\t\t\t\t<xr:State>Extended</xr:State>"
            ));
            assert_eq!(
                super::super::properties::guid_for(kind, "Module"),
                Some(MODULE)
            );
        }
        assert_eq!(super::super::properties::meaning("Catalog", MODULE), None);
    }

    #[test]
    fn base_mapping_is_retained_but_only_controlled_mappings_are_printed() {
        for kind in ["Catalog", "Document", "Enum", "CommonModule"] {
            let id = "81390000-0000-4000-8000-000000000003";
            let xml = format!(
                "<MetaDataObject>\r\n\t<{kind} uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>Sample</Name>\r\n\t\t\t<Comment/>\r\n\t\t</Properties>\r\n\t</{kind}>\r\n</MetaDataObject>"
            );
            let mapped = header(id, &[]);
            let ctx = context(mapped.clone());
            let projected = project_object_xml(&xml, &ctx).unwrap();
            assert!(projected.contains("<ObjectBelonging>Adopted</ObjectBelonging>"));
            assert!(!projected.contains("ExtendedConfigurationObject"));
            assert_eq!(
                ctx.adopted(id).unwrap().extended_object,
                mapped.extended_object
            );
            let controlled = header(id, &[EXTENDED_OBJECT]);
            let explicit = project_object_xml(&xml, &context(controlled.clone())).unwrap();
            assert!(explicit.contains("<ExtendedConfigurationObject>640d7486-8abd-40aa-a244-2ed899b7225a</ExtendedConfigurationObject>"));
            let missing = AdoptedHeader {
                extended_object: None,
                ..controlled
            };
            assert!(project_object_xml(&xml, &context(missing)).is_err());
        }
    }

    #[test]
    fn notify_adopted_attribute_is_projected_but_a_module_refuses_it() {
        let xml = "<MetaDataObject>\r\n\t<Catalog uuid=\"e3000000-0000-4000-8000-000000000001\">\r\n\t\t<Properties>\r\n\t\t\t<Name>C</Name>\r\n\t\t</Properties>\r\n\t\t<ChildObjects>\r\n\t\t\t<Attribute uuid=\"e3000000-0000-4000-8000-000000000002\">\r\n\t\t\t\t<Properties>\r\n\t\t\t\t\t<Name>A</Name>\r\n\t\t\t\t\t<Comment/>\r\n\t\t\t\t</Properties>\r\n\t\t\t</Attribute>\r\n\t\t</ChildObjects>\r\n\t</Catalog>\r\n</MetaDataObject>";
        let adopted = header(
            "e3000000-0000-4000-8000-000000000002",
            &[(EXTENDED_OBJECT.0, STATE_NOTIFY)],
        );
        let result = project_object_xml(xml, &context(adopted)).unwrap();
        assert!(result.contains("<xr:Property>ExtendedConfigurationObject</xr:Property>\r\n\t\t\t\t\t\t<xr:State>Notify</xr:State>"));

        let mut module = module_header();
        module.properties[0].1 = STATE_NOTIFY;
        assert!(project_object_xml(MODULE_XML, &context(module)).is_err());
    }

    #[test]
    fn adopted_property_states_uncontrolled_match_the_control_xml() {
        const ID: &str = "e3000000-0000-4000-8000-000000000009";
        // State 0 only. The same GUID on a different class can be controllable.
        let cases: &[(&str, &[&str])] = &[
            (
                "2b017861-cb7f-449d-812a-3bd6a81b0177",
                &["DataProcessor", "Report"],
            ),
            (
                "98388ad1-7b6f-4049-bfdb-02b3e3789cdc",
                &["BusinessProcess", "Catalog", "Document"],
            ),
            (
                "367b60f5-2ad5-4399-a6b0-3dd8e4ac3650",
                &["BusinessProcess", "Catalog", "Enum", "InformationRegister"],
            ),
            (
                "4f0c02fe-c9da-4f51-ae93-e69119d4eb2c",
                &["BusinessProcess", "Catalog", "Document", "Enum"],
            ),
            ("b69601f5-4cf6-11d4-9415-008048da11f9", &["BusinessProcess"]),
            (
                "b69601f6-4cf6-11d4-9415-008048da11f9",
                &["BusinessProcess", "Enum"],
            ),
            ("c6c9689d-2978-42e8-863f-0280c6a85b56", &["BusinessProcess"]),
            ("d44b8a1c-43c9-408d-a415-861b6f9005f5", &["CommonPicture"]),
        ];
        for &(guid, kinds) in cases {
            for kind in kinds {
                let xml = format!(
                    "<{kind} uuid=\"{ID}\">\r\n\t<Properties>\r\n\t\t<Name>Example</Name>\r\n\t\t<Comment/>\r\n\t\t<Synonym/>\r\n\t</Properties>\r\n</{kind}>"
                );
                let control =
                    project_object_xml(&xml, &context(header(ID, &[EXTENDED_OBJECT]))).unwrap();
                for state in [0, 2, 3] {
                    let ctx = context(header(ID, &[EXTENDED_OBJECT, (guid, state)]));
                    let projected = project_object_xml(&xml, &ctx);
                    if state == 0 {
                        assert_eq!(projected.unwrap(), control, "{kind} {guid}");
                        assert!(
                            ctx.adopted(ID)
                                .unwrap()
                                .properties
                                .contains(&(guid.into(), 0))
                        );
                    } else {
                        assert!(
                            projected.unwrap_err().to_string().contains(guid),
                            "{kind} {guid} {state}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn adopted_property_states_nested_dimension_keeps_the_register_xml() {
        const REGISTER: &str = "e3000000-0000-4000-8000-000000000010";
        const KEY: &str = "e3000000-0000-4000-8000-000000000011";
        const MASTER: &str = "25160ea0-0ab1-11d6-a3c7-0050bae0a776";
        let xml = format!(
            "<InformationRegister uuid=\"{REGISTER}\">\r\n\t<Properties>\r\n\t\t<Name>Example</Name>\r\n\t\t<Comment/>\r\n\t</Properties>\r\n\t<ChildObjects>\r\n\t\t<Dimension uuid=\"{KEY}\">\r\n\t\t\t<Properties>\r\n\t\t\t\t<Name>Key</Name>\r\n\t\t\t\t<Comment/>\r\n\t\t\t\t<Master>true</Master>\r\n\t\t\t</Properties>\r\n\t\t</Dimension>\r\n\t</ChildObjects>\r\n</InformationRegister>"
        );
        let project = |props: &[(&str, u8)]| {
            let ctx =
                ExtensionContext::new([header(REGISTER, &[EXTENDED_OBJECT]), header(KEY, props)]);
            project_object_xml(&xml, &ctx)
        };
        let control = project(&[EXTENDED_OBJECT]).unwrap();
        assert_eq!(
            control
                .matches("<ObjectBelonging>Adopted</ObjectBelonging>")
                .count(),
            2
        );
        assert!(!control.contains("<Master>"));
        assert_eq!(project(&[EXTENDED_OBJECT, (MASTER, 0)]).unwrap(), control);
        for state in [2, 3] {
            assert!(project(&[EXTENDED_OBJECT, (MASTER, state)]).is_err());
        }
        assert!(project_object_xml(&xml, &context(header(REGISTER, &[(MASTER, 0)]))).is_err());
    }

    #[test]
    fn adopted_property_states_only_emit_the_verified_elements() {
        const ID: &str = "e3000000-0000-4000-8000-000000000012";
        for (kind, guid, state, property) in [
            (
                "Catalog",
                "8c626437-9d8e-44dc-b70d-fc827b097643",
                3,
                "<AuxiliaryFolderChoiceForm/>",
            ),
            (
                "Catalog",
                "53c0f725-cc2e-4a43-a19b-3740401a996b",
                3,
                "<AuxiliaryFolderForm/>",
            ),
            (
                "Task",
                "37f2fa9f-b276-11d4-9435-004095e12fc7",
                2,
                "<DescriptionLength>25</DescriptionLength>",
            ),
            (
                "Task",
                "6ac2b7da-1ae1-4c98-9cc9-45415e84ac92",
                2,
                "<MainAddressingAttribute/>",
            ),
            (
                "BusinessProcess",
                "e0084c38-04d3-4089-a4f0-40735edd1528",
                2,
                "<Task/>",
            ),
        ] {
            let xml = format!(
                "<{kind} uuid=\"{ID}\">\r\n\t<Properties>\r\n\t\t<Name>Example</Name>\r\n\t\t<Comment/>\r\n\t\t{property}\r\n\t</Properties>\r\n</{kind}>"
            );
            let project = |state| {
                project_object_xml(
                    &xml,
                    &context(header(ID, &[EXTENDED_OBJECT, (guid, state)])),
                )
            };
            let control =
                project_object_xml(&xml, &context(header(ID, &[EXTENDED_OBJECT]))).unwrap();
            let expected = control.replace(
                "\t</Properties>",
                &format!("\t\t{property}\r\n\t</Properties>"),
            );
            assert_eq!(project(state).unwrap(), expected, "{kind} {guid}");
            if kind == "Catalog" {
                assert_eq!(project(0).unwrap(), control);
            } else {
                assert!(project(0).is_err());
            }
            assert!(project(if state == 2 { 3 } else { 2 }).is_err());
        }
    }

    #[test]
    fn adopted_default_form_properties_preserve_empty_and_named_references() {
        const ID: &str = "e3000000-0000-4000-8000-000000000008";
        for (kind, name, property, guid, target, child_objects) in [
            (
                "Constant",
                "C",
                "DefaultForm",
                "3e8c558e-64b4-405d-8ad3-7faf63b866ba",
                "CommonForm.Constants",
                "",
            ),
            (
                "InformationRegister",
                "R",
                "DefaultListForm",
                "b69601f5-4cf6-11d4-9415-008048da11f9",
                "InformationRegister.R.Form.List",
                "\r\n\t\t<ChildObjects/>",
            ),
        ] {
            for controlled in [
                format!("<{property}/>"),
                format!("<{property}>{target}</{property}>"),
            ] {
                let xml = format!(
                    "<MetaDataObject>\r\n\t<{kind} uuid=\"{ID}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>{name}</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<Synonym/>\r\n\t\t\t{controlled}\r\n\t\t</Properties>\r\n\t</{kind}>\r\n</MetaDataObject>"
                );
                let projected =
                    project_object_xml(&xml, &context(header(ID, &[EXTENDED_OBJECT, (guid, 2)])))
                        .unwrap();
                assert_eq!(
                    projected,
                    format!(
                        "<MetaDataObject>\r\n\t<{kind} uuid=\"{ID}\">\r\n\t\t<InternalInfo/>\r\n\t\t<Properties>\r\n\t\t\t<ObjectBelonging>Adopted</ObjectBelonging>\r\n\t\t\t<Name>{name}</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<ExtendedConfigurationObject>640d7486-8abd-40aa-a244-2ed899b7225a</ExtendedConfigurationObject>\r\n\t\t\t{controlled}\r\n\t\t</Properties>{child_objects}\r\n\t</{kind}>\r\n</MetaDataObject>"
                    )
                );
                let extended = project_object_xml(
                    &xml,
                    &context(header(ID, &[EXTENDED_OBJECT, (guid, STATE_EXTENDED)])),
                )
                .unwrap();
                let empty = controlled.ends_with("/>");
                if empty || kind == "InformationRegister" {
                    assert_eq!(extended, projected);
                } else {
                    assert!(extended.contains(&format!("<xr:Property>{property}</xr:Property>")));
                    assert!(extended.contains("<xr:State>Extended</xr:State>"));
                    assert!(extended.contains(&controlled));
                }
            }
        }
    }

    /// A register with no children of its own still prints `<ChildObjects/>`
    /// when adopted (`external/adopted/props_b2`); a subsystem prints its
    /// (empty) `<Content/>` whether the extension controls it or not.
    #[test]
    fn adopted_registers_and_subsystems_print_what_the_platform_prints_when_empty() {
        let register = "<MetaDataObject>\r\n\t<InformationRegister uuid=\"e3000000-0000-4000-8000-000000000006\">\r\n\t\t<Properties>\r\n\t\t\t<Name>R</Name>\r\n\t\t\t<Comment/>\r\n\t\t</Properties>\r\n\t</InformationRegister>\r\n</MetaDataObject>";
        let projected = project_object_xml(
            register,
            &context(header(
                "e3000000-0000-4000-8000-000000000006",
                &[EXTENDED_OBJECT],
            )),
        )
        .unwrap();
        assert!(
            projected
                .contains("\t\t</Properties>\r\n\t\t<ChildObjects/>\r\n\t</InformationRegister>"),
            "{projected}"
        );
        // Children the row has stay as they are.
        let with_children = register.replace(
            "\t\t</Properties>\r\n",
            "\t\t</Properties>\r\n\t\t<ChildObjects>\r\n\t\t\t<Dimension/>\r\n\t\t</ChildObjects>\r\n",
        );
        let projected = project_object_xml(
            &with_children,
            &context(header(
                "e3000000-0000-4000-8000-000000000006",
                &[EXTENDED_OBJECT],
            )),
        )
        .unwrap();
        assert_eq!(projected.matches("<ChildObjects").count(), 1, "{projected}");

        let subsystem = "<MetaDataObject>\r\n\t<Subsystem uuid=\"e3000000-0000-4000-8000-000000000007\">\r\n\t\t<Properties>\r\n\t\t\t<Name>S</Name>\r\n\t\t\t<Comment/>\r\n\t\t</Properties>\r\n\t</Subsystem>\r\n</MetaDataObject>";
        let projected = project_object_xml(
            subsystem,
            &context(header(
                "e3000000-0000-4000-8000-000000000007",
                &[EXTENDED_OBJECT],
            )),
        )
        .unwrap();
        assert!(
            projected.contains(
                "</ExtendedConfigurationObject>\r\n\t\t\t<Content/>\r\n\t\t</Properties>"
            ),
            "{projected}"
        );
    }

    /// The header of a catalog lists its modules in any order; the platform
    /// writes their states in one (fixture `external/adopted/catalog_modules`).
    #[test]
    fn the_states_of_an_adopted_object_come_out_in_the_platforms_order() {
        let catalog = "<MetaDataObject>\r\n\t<Catalog uuid=\"e0000000-0000-4000-8000-000000000002\">\r\n\t\t<Properties>\r\n\t\t\t<Name>C</Name>\r\n\t\t\t<Comment/>\r\n\t\t</Properties>\r\n\t\t<ChildObjects/>\r\n\t</Catalog>\r\n</MetaDataObject>";
        let projected = project_object_xml(
            catalog,
            &context(header(
                "e0000000-0000-4000-8000-000000000002",
                &[
                    EXTENDED_OBJECT,
                    ("d1b64a2c-8078-4982-8190-8f81aefda192", 3),
                    ("a637f77f-3840-441d-a1c3-699c8c5cb7e0", 3),
                ],
            )),
        )
        .unwrap();
        let object_module = projected.find("<xr:Property>ObjectModule<").unwrap();
        let manager_module = projected.find("<xr:Property>ManagerModule<").unwrap();
        assert!(object_module < manager_module, "{projected}");
    }

    /// Native 8.3 widened/DefinedType stores Type as Extended (state 3),
    /// with a nonempty default own type that must not become CheckValue.
    /// The 8.5 demo's two widened DefinedTypes instead record Type (state 2)
    /// with an empty own type; native export keeps their empty CheckValue.
    #[test]
    fn defined_type_checked_value_follows_adoption_state_in_both_dialects() {
        const UUID: &str = "e4000000-0000-4000-8000-000000000003";
        const TYPE: &str = "b1053250-abe6-11d4-9434-004095e12fc7";
        for dialect in ["2.20", "2.21"] {
            for (state, own) in [
                (2, "\t\t\t<Type/>"),
                (
                    3,
                    "\t\t\t<Type>\r\n\t\t\t\t<v8:Type>xs:string</v8:Type>\r\n\t\t\t</Type>",
                ),
            ] {
                let mut adoption = header(UUID, &[EXTENDED_OBJECT, (TYPE, state)]);
                adoption.added_values.push((
                    TYPE.to_owned(),
                    3,
                    "{\"#\",f5c65050-3bbb-11d5-b988-0050bae0a95d,{\"Pattern\",{\"S\",20,0}}}"
                        .to_owned(),
                ));
                let context = context(adoption);
                context.note_indexes(&BTreeMap::new(), &BTreeMap::new());
                let xml = format!(
                    "<MetaDataObject version=\"{dialect}\">\r\n\t<DefinedType uuid=\"{UUID}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>D</Name>\r\n\t\t\t<Comment/>\r\n{own}\r\n\t\t</Properties>\r\n\t</DefinedType>\r\n</MetaDataObject>"
                );
                let projected = project_object_xml(&xml, &context).unwrap();
                assert_eq!(
                    projected.contains("<xr:CheckValue xsi:type=\"v8:TypeDescription\"/>"),
                    state == 2,
                    "{dialect}, state {state}: {projected}"
                );
                assert!(!projected.contains("<xr:CheckValue xsi:type=\"v8:TypeDescription\">"));
                assert!(projected.contains("<xr:ExtendValue xsi:type=\"v8:TypeDescription\">"));
                assert!(projected.contains("<v8:Length>20</v8:Length>"));
                assert!(projected.contains("<xr:State>MultiState</xr:State>"));
                if state == 3 {
                    assert!(!projected.contains("<v8:Type>xs:string</v8:Type>\r\n\t\t\t</Type>"));
                }
            }
        }
    }

    #[test]
    fn adopted_functional_option_keeps_its_location_and_extended_content() {
        const ID: &str = "81390000-0000-4000-8000-000000000001";
        let xml = format!(
            "<MetaDataObject>\r\n\t<FunctionalOption uuid=\"{ID}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>Feature</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<Location>Constant.Enabled</Location>\r\n\t\t\t<Content/>\r\n\t\t</Properties>\r\n\t</FunctionalOption>\r\n</MetaDataObject>"
        );
        let base = header(
            ID,
            &[
                EXTENDED_OBJECT,
                ("98eafc16-765b-49e5-95c7-1f2a20625a01", 2),
                ("93a0e223-71ec-4c9d-8020-a62842ce0560", 3),
            ],
        );
        let projected = project_object_xml(&xml, &context(base)).unwrap();
        assert!(projected.contains("<Location>Constant.Enabled</Location>"));
        assert!(projected.contains("<Content/>"));
        assert!(projected.contains("<xr:Property>Content</xr:Property>"));
        assert!(!projected.contains("<xr:Property>Location</xr:Property>"));
    }

    #[test]
    fn adopted_subscription_reports_notify_without_copying_the_source_list() {
        const ID: &str = "81390000-0000-4000-8000-000000000003";
        const SOURCE: &str = "41721fe8-6dcb-4585-9ec2-5577d430cf6b";
        let fields = ["1", "1", SOURCE, "4", super::super::NIL_UUID, "0"];
        let header = super::super::adopted_header_from_fields(
            ID,
            &fields,
            ibcmd_format_schema::md_object::MdHeaderRevision::V3,
        )
        .unwrap();
        let xml = |kind| {
            format!(
                "<MetaDataObject>\r\n\t<{kind} uuid=\"{ID}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>OnWrite</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<Source/>\r\n\t\t</Properties>\r\n\t</{kind}>\r\n</MetaDataObject>"
            )
        };
        let projected =
            project_object_xml(&xml("EventSubscription"), &context(header.clone())).unwrap();
        assert!(projected.contains("<xr:Property>Source</xr:Property>"));
        assert!(projected.contains("<xr:State>Notify</xr:State>"));
        assert!(!projected.contains("<Source"));
        assert!(project_object_xml(&xml("Catalog"), &context(header)).is_err());
    }

    #[test]
    fn adopted_register_keeps_selected_values_but_only_the_manager_state() {
        const ID: &str = "81390000-0000-4000-8000-000000000002";
        let xml = format!(
            "<MetaDataObject>\r\n\t<InformationRegister uuid=\"{ID}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>Example</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<DefaultRecordForm>InformationRegister.Example.Form.Record</DefaultRecordForm>\r\n\t\t\t<DefaultListForm>InformationRegister.Example.Form.Rows</DefaultListForm>\r\n\t\t</Properties>\r\n\t</InformationRegister>\r\n</MetaDataObject>"
        );
        let adopted = header(
            ID,
            &[
                EXTENDED_OBJECT,
                ("b69601f5-4cf6-11d4-9415-008048da11f9", 3),
                ("d1b64a2c-8078-4982-8190-8f81aefda192", 3),
                ("353c5ce0-0b3c-11d6-a3c7-0050bae0a776", 3),
            ],
        );
        let projected = project_object_xml(&xml, &context(adopted)).unwrap();
        assert!(projected.contains("<xr:Property>ManagerModule</xr:Property>"));
        assert!(!projected.contains("<xr:Property>DefaultRecordForm</xr:Property>"));
        assert!(!projected.contains("<xr:Property>DefaultListForm</xr:Property>"));
        assert!(projected.contains(
            "<DefaultRecordForm>InformationRegister.Example.Form.Record</DefaultRecordForm>"
        ));
        assert!(
            projected.contains(
                "<DefaultListForm>InformationRegister.Example.Form.Rows</DefaultListForm>"
            )
        );
    }

    #[test]
    fn adopted_module_blocks_are_scoped_to_their_metadata_classes() {
        use crate::mssql_dump::extension::properties::{Meaning, meaning};
        let manager = "d1b64a2c-8078-4982-8190-8f81aefda192";
        for kind in [
            "Document",
            "Report",
            "DataProcessor",
            "Enum",
            "Constant",
            "AccumulationRegister",
            "ExchangePlan",
        ] {
            assert_eq!(
                meaning(kind, manager),
                Some(Meaning::Block("ManagerModule")),
                "{kind}"
            );
        }
        assert_eq!(meaning("FunctionalOption", manager), None);
        let object = "a637f77f-3840-441d-a1c3-699c8c5cb7e0";
        for kind in ["Report", "DataProcessor", "ExchangePlan"] {
            assert_eq!(
                meaning(kind, object),
                Some(Meaning::Block("ObjectModule")),
                "{kind}"
            );
        }
        let command = "078a6af8-d22c-4248-9c33-7e90075a3d2c";
        for kind in ["CommonCommand", "Command"] {
            assert_eq!(
                meaning(kind, command),
                Some(Meaning::Block("CommandModule")),
                "{kind}"
            );
        }
        use crate::mssql_dump::extension::properties::guid_for;
        for (kind, property, guid, name) in [
            (
                "AccumulationRegister",
                Meaning::Block("RecordSetModule"),
                "9f36fd70-4bf4-47f6-b235-935f73aab43f",
                "RecordSetModule",
            ),
            (
                "Constant",
                Meaning::Block("ValueManagerModule"),
                "3e58c91f-9aaa-4f42-8999-4baf33907b75",
                "ValueManagerModule",
            ),
            (
                "ExchangePlan",
                Meaning::PropertyWithState("DefaultObjectForm"),
                "b69601f3-4cf6-11d4-9415-008048da11f9",
                "DefaultObjectForm",
            ),
            (
                "ExchangePlan",
                Meaning::PropertyWithState("DefaultListForm"),
                "b69601f5-4cf6-11d4-9415-008048da11f9",
                "DefaultListForm",
            ),
        ] {
            assert_eq!(meaning(kind, guid), Some(property), "{kind}.{name}");
            assert_eq!(guid_for(kind, name), Some(guid));
        }
    }

    #[test]
    fn v4_checked_scalar_on_an_adopted_module_keeps_its_state() {
        let mut adopted = module_header();
        let server =
            ibcmd_format_schema::extension_properties::guid_for("CommonModule", "Server").unwrap();
        adopted.manual_check_properties = vec![server.to_owned()];
        let xml = MODULE_XML.replace("2.20", "2.22");
        let projected = project_object_xml(&xml, &context(adopted)).unwrap();
        assert!(projected.contains("<Server>true</Server>"));
        assert!(
            projected.contains(
                "<xr:Property>Server</xr:Property>\r\n\t\t\t\t<xr:State>CheckedManual</xr:State>"
            ),
            "{projected}"
        );
        assert!(projected.contains("<xr:Property>Module</xr:Property>"));
    }

    #[test]
    fn repeated_recorded_property_cannot_hide_an_unmapped_manual_check() {
        let mut adopted = module_header();
        let server =
            ibcmd_format_schema::extension_properties::guid_for("CommonModule", "Server").unwrap();
        adopted.properties.push((server.into(), STATE_RECORDED));
        adopted.manual_check_properties =
            vec![server.into(), "10000000-0000-4000-8000-0000000000b1".into()];
        let error =
            project_object_xml(&MODULE_XML.replace("2.20", "2.22"), &context(adopted)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("cannot project all CheckedManual")
        );
    }

    #[test]
    fn xml_2_22_projects_missing_and_change_actions_and_manual_checks() {
        let id = "10000000-0000-4000-8000-0000000000b1";
        let base = "640d7486-8abd-40aa-a244-2ed899b7225a";
        let xml = format!(
            "<MetaDataObject version=\"2.22\">\r\n\t<Form uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>F</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<FormType>Managed</FormType>\r\n\t\t</Properties>\r\n\t</Form>\r\n</MetaDataObject>"
        );
        let form_type =
            ibcmd_format_schema::extension_properties::guid_for("Form", "FormType").unwrap();
        let mut adopted = header(id, &[EXTENDED_OBJECT, (form_type, 2)]);
        adopted.action_on_configuration_object_missing =
            ActionOnConfigurationObjectMissing::Warning;
        adopted.action_on_configuration_extension_change_error =
            Some(ActionOnConfigurationExtensionChangeError::Error);
        let projected = project_object_xml(&xml, &context(adopted)).unwrap();
        let expected = format!(
            "<ExtendedConfigurationObject>{base}</ExtendedConfigurationObject>\r\n\t\t\t<ActionOnConfigurationObjectMissing>Warning</ActionOnConfigurationObjectMissing>\r\n\t\t\t<ActionOnConfigurationExtensionChangeError>Error</ActionOnConfigurationExtensionChangeError>\r\n\t\t\t<FormType>Managed</FormType>"
        );
        assert!(projected.contains(&expected), "{projected}");

        let template_id = "10000000-0000-4000-8000-0000000000b2";
        let template_xml = format!(
            "<MetaDataObject version=\"2.22\">\r\n\t<CommonTemplate uuid=\"{template_id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>T</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<TemplateType>SpreadsheetDocument</TemplateType>\r\n\t\t</Properties>\r\n\t</CommonTemplate>\r\n</MetaDataObject>"
        );
        let mut template = header(template_id, &[EXTENDED_OBJECT]);
        template.action_on_configuration_extension_change_error =
            Some(ActionOnConfigurationExtensionChangeError::Ignore);
        let projected = project_object_xml(&template_xml, &context(template)).unwrap();
        let missing = projected
            .find("ActionOnConfigurationObjectMissing>Auto")
            .unwrap();
        let template_type = projected.find("<TemplateType>").unwrap();
        let change = projected
            .find("ActionOnConfigurationExtensionChangeError>Ignore")
            .unwrap();
        assert!(
            missing < template_type && template_type < change,
            "{projected}"
        );

        let type_property = ibcmd_format_schema::extension_properties::TYPE_PROPERTY;
        let catalog_id = "10000000-0000-4000-8000-0000000000b3";
        let catalog_xml = format!(
            "<MetaDataObject version=\"2.22\">\r\n\t<Catalog uuid=\"{catalog_id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>C</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<Type><v8:Type>xs:string</v8:Type></Type>\r\n\t\t</Properties>\r\n\t\t<ChildObjects/>\r\n\t</Catalog>\r\n</MetaDataObject>"
        );
        let mut catalog = header(catalog_id, &[(type_property, 2)]);
        catalog.extended_object = None;
        catalog.manual_check_properties = vec![type_property.to_owned()];
        let projected = project_object_xml(&catalog_xml, &context(catalog)).unwrap();
        assert!(
            projected.contains(
                "<xr:Property>Type</xr:Property>\r\n\t\t\t\t<xr:State>CheckedManual</xr:State>"
            ),
            "{projected}"
        );
    }

    #[test]
    fn xml_without_adopted_objects_is_returned_unchanged() {
        let other = ExtensionContext::new([]);
        assert_eq!(project_object_xml(MODULE_XML, &other).unwrap(), MODULE_XML);
    }

    #[test]
    fn an_unknown_property_id_is_refused() {
        let mut header = module_header();
        header
            .properties
            .push(("00000000-1111-2222-3333-444444444444".to_owned(), 2));
        assert!(project_object_xml(MODULE_XML, &context(header)).is_err());
    }

    #[test]
    fn adopted_properties_and_uncontrolled_template_project_to_native_xml() {
        use crate::mssql_dump::extension::properties::{Meaning, meaning};

        // Verify all 12 empirically verified (Kind, GUID) mappings from c03.
        for (kind, guid, expected) in [
            (
                "AccountingRegister",
                "9f36fd70-4bf4-47f6-b235-935f73aab43f",
                Meaning::Block("RecordSetModule"),
            ),
            (
                "BusinessProcess",
                "a637f77f-3840-441d-a1c3-699c8c5cb7e0",
                Meaning::Block("ObjectModule"),
            ),
            (
                "BusinessProcess",
                "d1b64a2c-8078-4982-8190-8f81aefda192",
                Meaning::Block("ManagerModule"),
            ),
            (
                "Catalog",
                "97f5ad64-29e4-410f-8ead-ec0dd5c5e58d",
                Meaning::Property("ExtendedListPresentation"),
            ),
            (
                "ChartOfAccounts",
                "37f2fa9d-b276-11d4-9435-004095e12fc7",
                Meaning::PropertyWithState("CodeLength"),
            ),
            (
                "ChartOfAccounts",
                "d1b64a2c-8078-4982-8190-8f81aefda192",
                Meaning::Block("ManagerModule"),
            ),
            (
                "ChartOfCharacteristicTypes",
                "37f2fa9f-b276-11d4-9435-004095e12fc7",
                Meaning::PropertyWithState("DescriptionLength"),
            ),
            (
                "Dimension",
                "3ea6b350-4e3e-431e-a01b-42c34ee6d55c",
                Meaning::Property("Balance"),
            ),
            (
                "Report",
                "3e8c558e-64b4-405d-8ad3-7faf63b866ba",
                Meaning::Property("DefaultForm"),
            ),
            (
                "Report",
                "60b51f1c-0ba8-4004-bfe3-430bd20b68a8",
                Meaning::Property("DefaultSettingsForm"),
            ),
            (
                "Task",
                "d1b64a2c-8078-4982-8190-8f81aefda192",
                Meaning::Block("ManagerModule"),
            ),
            (
                "Template",
                "8eb4fad1-1fa6-403e-970f-2c12dbb43e23",
                Meaning::Block("Template"),
            ),
        ] {
            assert_eq!(meaning(kind, guid), Some(expected), "{kind} {guid}");
        }

        let crlf = |s: &str| s.replace("\r\n", "\n").replace('\n', "\r\n");

        // Uncontrolled Template block (state 0): emits <InternalInfo/> without PropertyState.
        let tpl_xml = crlf(include_str!(
            "../../../tests/fixtures/adopted-properties/template-uncontrolled.xml"
        ));
        let tpl_header = header(
            "40000000-0000-4000-8000-000000000001",
            &[("8eb4fad1-1fa6-403e-970f-2c12dbb43e23", 0), EXTENDED_OBJECT],
        );
        let tpl_out = project_object_xml(&tpl_xml, &context(tpl_header)).unwrap();
        assert!(tpl_out.contains("<InternalInfo/>"), "{tpl_out}");
        assert!(!tpl_out.contains("<xr:PropertyState>"), "{tpl_out}");
        assert!(
            tpl_out.contains("<TemplateType>DataCompositionSchema</TemplateType>"),
            "{tpl_out}"
        );

        // Non-template block with state 0 must still fail closed.
        let mut bad_module = module_header();
        bad_module
            .properties
            .push(("d5963243-262e-4398-b4d7-fb16d06484f6".to_owned(), 0));
        assert!(project_object_xml(MODULE_XML, &context(bad_module)).is_err());

        // Report DefaultForm / DefaultSettingsForm / DefaultVariantForm project without PropertyState.
        let rep_xml = crlf(include_str!(
            "../../../tests/fixtures/adopted-properties/report-forms.xml"
        ));
        let rep_header = header(
            "40000000-0000-4000-8000-000000000002",
            &[
                EXTENDED_OBJECT,
                ("3e8c558e-64b4-405d-8ad3-7faf63b866ba", 3),
                ("60b51f1c-0ba8-4004-bfe3-430bd20b68a8", 3),
                ("1021f579-255c-47c6-a880-01bfd163449e", 3),
            ],
        );
        let rep_out = project_object_xml(&rep_xml, &context(rep_header)).unwrap();
        assert!(
            rep_out.contains("<DefaultForm>Report.SampleReport.Form.MainForm</DefaultForm>"),
            "{rep_out}"
        );
        assert!(
            rep_out.contains(
                "<DefaultSettingsForm>Report.SampleReport.Form.SettingsForm</DefaultSettingsForm>"
            ),
            "{rep_out}"
        );
        assert!(
            rep_out.contains(
                "<DefaultVariantForm>Report.SampleReport.Form.VariantForm</DefaultVariantForm>"
            ),
            "{rep_out}"
        );
        assert!(!rep_out.contains("<xr:PropertyState>"), "{rep_out}");

        // Catalog ExtendedListPresentation & ExtendedObjectPresentation.
        let cat_xml = crlf(include_str!(
            "../../../tests/fixtures/adopted-properties/catalog-extended-presentations.xml"
        ));
        let cat_header = header(
            "40000000-0000-4000-8000-000000000003",
            &[
                EXTENDED_OBJECT,
                ("3613fe2b-442b-4723-a0dd-4bad030dcfa5", 3),
                ("97f5ad64-29e4-410f-8ead-ec0dd5c5e58d", 3),
            ],
        );
        let cat_out = project_object_xml(&cat_xml, &context(cat_header)).unwrap();
        assert!(
            cat_out.contains("<ExtendedObjectPresentation>"),
            "{cat_out}"
        );
        assert!(cat_out.contains("<ExtendedListPresentation>"), "{cat_out}");
        assert!(!cat_out.contains("<ObjectPresentation/>"), "{cat_out}");

        // AccountingRegister RecordSetModule + Dimension Balance.
        let reg_xml = crlf(include_str!(
            "../../../tests/fixtures/adopted-properties/accounting-register-balance-dimension.xml"
        ));
        let reg_ctx = ExtensionContext::new([
            header(
                "40000000-0000-4000-8000-000000000004",
                &[EXTENDED_OBJECT, ("9f36fd70-4bf4-47f6-b235-935f73aab43f", 3)],
            ),
            header(
                "40000000-0000-4000-8000-000000000041",
                &[
                    EXTENDED_OBJECT,
                    ("3ea6b350-4e3e-431e-a01b-42c34ee6d55c", 2),
                    ("b1053250-abe6-11d4-9434-004095e12fc7", 2),
                ],
            ),
        ]);
        let reg_out = project_object_xml(&reg_xml, &reg_ctx).unwrap();
        assert!(
            reg_out.contains("<xr:Property>RecordSetModule</xr:Property>"),
            "{reg_out}"
        );
        assert!(reg_out.contains("<Balance>true</Balance>"), "{reg_out}");
    }

    #[test]
    fn uncontrolled_extended_object_and_multi_properties_omit_xml_and_fail_closed_when_unknown() {
        // State 0 ExtendedConfigurationObject omits <ExtendedConfigurationObject>
        // on both top-level and nested adopted elements while keeping the base UUID.
        let nested_xml = "<MetaDataObject>\r\n\t<Document uuid=\"00000000-0000-4000-8000-00000000001e\">\r\n\t\t<Properties>\r\n\t\t\t<Name>Item</Name>\r\n\t\t\t<Comment/>\r\n\t\t</Properties>\r\n\t\t<ChildObjects>\r\n\t\t\t<Attribute uuid=\"00000000-0000-4000-8000-000000000051\">\r\n\t\t\t\t<Properties>\r\n\t\t\t\t\t<Name>Field</Name>\r\n\t\t\t\t\t<Comment/>\r\n\t\t\t\t</Properties>\r\n\t\t\t</Attribute>\r\n\t\t</ChildObjects>\r\n\t</Document>\r\n</MetaDataObject>";
        let ctx = ExtensionContext::new([
            header(
                "00000000-0000-4000-8000-00000000001e",
                &[EXTENDED_OBJECT, ("367b60f5-2ad5-4399-a6b0-3dd8e4ac3650", 0)],
            ),
            header(
                "00000000-0000-4000-8000-000000000051",
                &[(EXTENDED_OBJECT.0, STATE_NOT_CONTROLLED)],
            ),
        ]);
        let projected = project_object_xml(nested_xml, &ctx).unwrap();
        assert_eq!(
            projected.matches("<ExtendedConfigurationObject>").count(),
            1
        );
        assert!(
            ctx.adopted("00000000-0000-4000-8000-000000000051")
                .unwrap()
                .extended_object
                .is_some()
        );

        // State 0 on Multi properties (DefinedType.Type and Command.CommandParameterType)
        // emits neither the property nor MultiState.
        let dt_xml = "<MetaDataObject>\r\n\t<DefinedType uuid=\"00000000-0000-4000-8000-00000000001e\">\r\n\t\t<Properties>\r\n\t\t\t<Name>Item</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<Type/>\r\n\t\t</Properties>\r\n\t</DefinedType>\r\n</MetaDataObject>";
        let dt_out = project_object_xml(
            dt_xml,
            &context(header(
                "00000000-0000-4000-8000-00000000001e",
                &[EXTENDED_OBJECT, ("b1053250-abe6-11d4-9434-004095e12fc7", 0)],
            )),
        )
        .unwrap();
        assert!(!dt_out.contains("<Type"));
        assert!(!dt_out.contains("MultiState"));

        // State-0-only properties succeed in state 0 and remain fail-closed in state 2.
        let pic_xml = "<MetaDataObject>\r\n\t<CommonPicture uuid=\"00000000-0000-4000-8000-00000000001e\">\r\n\t\t<Properties>\r\n\t\t\t<Name>Item</Name>\r\n\t\t\t<Comment/>\r\n\t\t</Properties>\r\n\t</CommonPicture>\r\n</MetaDataObject>";
        let pic_ok = project_object_xml(
            pic_xml,
            &context(header(
                "00000000-0000-4000-8000-00000000001e",
                &[EXTENDED_OBJECT, ("475defa1-3251-4561-b313-24639a93ed63", 0)],
            )),
        );
        assert!(pic_ok.is_ok());
        let pic_err = project_object_xml(
            pic_xml,
            &context(header(
                "00000000-0000-4000-8000-00000000001e",
                &[EXTENDED_OBJECT, ("475defa1-3251-4561-b313-24639a93ed63", 2)],
            )),
        );
        assert!(pic_err.is_err());

        // Adopted Subsystem without 7f676314 still emits CommandInterface Extended.
        let sub_xml = "<MetaDataObject>\r\n\t<Subsystem uuid=\"00000000-0000-4000-8000-00000000001e\">\r\n\t\t<Properties>\r\n\t\t\t<Name>Item</Name>\r\n\t\t\t<Comment/>\r\n\t\t</Properties>\r\n\t</Subsystem>\r\n</MetaDataObject>";
        let sub_out = project_object_xml(
            sub_xml,
            &context(header(
                "00000000-0000-4000-8000-00000000001e",
                &[EXTENDED_OBJECT, ("58e51e5d-aee0-41ea-89c0-b0962a74d237", 0)],
            )),
        )
        .unwrap();
        assert!(sub_out.contains(
            "<xr:Property>CommandInterface</xr:Property>\r\n\t\t\t\t<xr:State>Extended</xr:State>"
        ));
    }

    #[test]
    fn recorded_document_numerator_keeps_the_value_and_only_explicit_checks() {
        let id = "fe87cad8-b9d5-5f0e-8253-3117ee178bd8";
        let numerator = "216e0434-4ec5-4d1b-8e60-643d982d5fd9";
        let length = "490eb6bd-24c4-4943-82aa-d0c4b666861b";
        for (version, manual) in [
            ("2.20", false),
            ("2.21", false),
            ("2.22", false),
            ("2.22", true),
        ] {
            let xml = format!(
                "<MetaDataObject version=\"{version}\">\r\n\t<Document uuid=\"{id}\">\r\n\t\t<InternalInfo/>\r\n\t\t<Properties>\r\n\t\t\t<Name>D</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<Numerator/>\r\n\t\t\t<NumberLength>12</NumberLength>\r\n\t\t\t<RegisterRecords/>\r\n\t\t</Properties>\r\n\t\t<ChildObjects/>\r\n\t</Document>\r\n</MetaDataObject>"
            );
            let mut adopted = header(
                id,
                &[
                    EXTENDED_OBJECT,
                    (numerator, STATE_RECORDED),
                    (length, STATE_EXTENDED),
                ],
            );
            if manual {
                adopted.manual_check_properties.push(numerator.into());
            }
            let context = context(adopted);
            let linked = "<Numerator>DocumentNumerator.Shared</Numerator>";
            let reference =
                project_object_xml(&xml.replace("<Numerator/>", linked), &context).unwrap();
            assert!(reference.contains(linked));
            let out = project_object_xml(&xml, &context).unwrap();
            assert!(out.contains("<Numerator/>\r\n\t\t\t<NumberLength>12</NumberLength>"));
            let check = out.find("<xr:Property>Numerator</xr:Property>");
            assert_eq!(check.is_some(), manual);
            if let Some(index) = check {
                assert!(out[index..].contains("<xr:State>CheckedManual</xr:State>"));
                assert!(index < out.find("<xr:Property>NumberLength</xr:Property>").unwrap());
            }
        }
    }

    #[test]
    fn adopted_child_notifications_follow_synonym_and_precede_type_and_form() {
        use ibcmd_format_schema::extension_properties::guid_for;
        let id = "e3000000-0000-4000-8000-000000000002";
        for version in ["2.20", "2.21", "2.22"] {
            for kind in [
                "Attribute",
                "Dimension",
                "Resource",
                "Form",
                "TabularSection",
                "EnumValue",
            ] {
                let (property, state, value, expected) = match kind {
                    "Form" => (
                        "Form",
                        STATE_EXTENDED,
                        "",
                        ["ExtendedConfigurationObject", "Form"],
                    ),
                    "TabularSection" | "EnumValue" => (
                        "Synonym",
                        if version == "2.22" {
                            STATE_RECORDED
                        } else {
                            STATE_NOTIFY
                        },
                        "",
                        ["Synonym", "ExtendedConfigurationObject"],
                    ),
                    _ => (
                        "Type",
                        STATE_RECORDED,
                        "\r\n\t\t\t<Type/>",
                        ["ExtendedConfigurationObject", "Type"],
                    ),
                };
                let guid = guid_for(kind, property).unwrap();
                let mut adopted = header(id, &[(EXTENDED_OBJECT.0, STATE_NOTIFY), (guid, state)]);
                if property == "Type" {
                    adopted.added_values.push((
                        guid.into(),
                        STATE_EXTENDED,
                        r##"{"#",f5c65050-3bbb-11d5-b988-0050bae0a95d,{"Pattern",{"B"}}}"##.into(),
                    ));
                } else if property == "Synonym" && version == "2.22" {
                    adopted.manual_check_properties.push(guid.into());
                }
                let context = context(adopted);
                context.note_indexes(&BTreeMap::new(), &BTreeMap::new());
                let xml = format!(
                    "<MetaDataObject version=\"{version}\">\r\n\t<{kind} uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>X</Name>\r\n\t\t\t<Synonym/>\r\n\t\t\t<Comment/>{value}\r\n\t\t</Properties>\r\n\t</{kind}>\r\n</MetaDataObject>"
                );
                let out = project_object_xml(&xml, &context).unwrap();
                let names = out
                    .lines()
                    .filter_map(|line| {
                        line.trim()
                            .strip_prefix("<xr:Property>")?
                            .strip_suffix("</xr:Property>")
                    })
                    .collect::<Vec<_>>();
                assert_eq!(names, expected, "{kind} {version}");
                assert!(out.contains("<xr:State>Notify</xr:State>"));
            }
        }
    }

    #[test]
    fn empty_extended_forms_have_values_without_state_entries() {
        use ibcmd_format_schema::extension_properties::guid_for;
        let id = "e3000000-0000-4000-8000-000000000002";
        for (kind, name) in [
            ("Catalog", "DefaultChoiceForm"),
            ("Document", "DefaultObjectForm"),
            ("InformationRegister", "DefaultRecordForm"),
            ("ExchangePlan", "DefaultListForm"),
        ] {
            let guid = guid_for(kind, name).unwrap();
            let xml = format!(
                "<MetaDataObject version=\"2.20\">\r\n\t<{kind} uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>X</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<{name}/>\r\n\t\t</Properties>\r\n\t</{kind}>\r\n</MetaDataObject>"
            );
            let adopted = header(id, &[EXTENDED_OBJECT, (guid, STATE_EXTENDED)]);
            let out = project_object_xml(&xml, &context(adopted)).unwrap();
            assert!(out.contains(&format!("<{name}/>")));
            assert!(!out.contains("<xr:PropertyState>"));
        }
    }

    #[test]
    fn adopted_checks_put_predefined_before_default_forms_then_modules() {
        use ibcmd_format_schema::extension_properties::{guid_allows_notify, guid_for};
        let id = "e3000000-0000-4000-8000-000000000002";
        for (kind, forms) in [
            (
                "Catalog",
                &[
                    "DefaultObjectForm",
                    "DefaultFolderForm",
                    "DefaultListForm",
                    "DefaultChoiceForm",
                    "DefaultFolderChoiceForm",
                ][..],
            ),
            (
                "Document",
                &["DefaultObjectForm", "DefaultListForm", "DefaultChoiceForm"],
            ),
            (
                "Report",
                &["DefaultForm", "DefaultSettingsForm", "DefaultVariantForm"],
            ),
        ] {
            let values = forms
                .iter()
                .map(|name| format!("\r\n\t\t\t<{name}/>"))
                .collect::<String>();
            let mut expected = Vec::new();
            if kind == "Catalog" {
                expected.push("Predefined");
            }
            expected.extend_from_slice(forms);
            expected.extend(["ObjectModule", "ManagerModule"]);
            for (version, state, modules) in [
                ("2.20", STATE_NOTIFY, STATE_EXTENDED),
                ("2.20", STATE_NOTIFY, STATE_NOTIFY),
                ("2.21", STATE_NOTIFY, STATE_NOTIFY),
                ("2.22", STATE_NOTIFY, STATE_NOTIFY),
                ("2.22", STATE_RECORDED, STATE_RECORDED),
            ] {
                let mut adopted = header(id, &[EXTENDED_OBJECT]);
                for &name in expected.iter().rev() {
                    let guid = guid_for(kind, name).unwrap();
                    let code = if name == "Predefined" {
                        STATE_EXTENDED
                    } else if name.ends_with("Module") {
                        modules
                    } else {
                        state
                    };
                    if code == STATE_RECORDED {
                        adopted.manual_check_properties.push(guid.into());
                    } else if code == STATE_NOTIFY {
                        assert!(guid_allows_notify(guid), "{kind}.{name}");
                    }
                    adopted.properties.push((guid.into(), code));
                }
                let xml = format!(
                    "<MetaDataObject version=\"{version}\">\r\n\t<{kind} uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>X</Name>\r\n\t\t\t<Comment/>{values}\r\n\t\t</Properties>\r\n\t</{kind}>\r\n</MetaDataObject>"
                );
                let out = project_object_xml(&xml, &context(adopted)).unwrap();
                let names = out
                    .lines()
                    .filter_map(|line| {
                        line.trim()
                            .strip_prefix("<xr:Property>")?
                            .strip_suffix("</xr:Property>")
                    })
                    .collect::<Vec<_>>();
                assert_eq!(names, expected, "{kind} {version}");
                let label = if state == STATE_NOTIFY {
                    "Notify"
                } else {
                    CHECKED_MANUAL_STATE
                };
                assert_eq!(
                    out.matches(&format!("<xr:State>{label}</xr:State>"))
                        .count(),
                    forms.len() + if modules == state { 2 } else { 0 }
                );
            }
        }
    }

    #[test]
    fn common_form_checks_print_the_link_then_an_extended_form() {
        use ibcmd_format_schema::extension_properties::guid_for;
        let id = "e3000000-0000-4000-8000-000000000002";
        let form = guid_for("CommonForm", "Form").unwrap();
        for state in [STATE_NOTIFY, STATE_RECORDED] {
            let mut adopted = header(id, &[(form, state), (EXTENDED_OBJECT.0, state)]);
            if state == STATE_RECORDED {
                adopted.manual_check_properties = vec![form.into(), EXTENDED_OBJECT.0.into()];
            }
            let xml = format!(
                "<MetaDataObject version=\"2.22\">\r\n\t<CommonForm uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>X</Name>\r\n\t\t\t<Comment/>\r\n\t\t</Properties>\r\n\t</CommonForm>\r\n</MetaDataObject>"
            );
            let out = project_object_xml(&xml, &context(adopted)).unwrap();
            let label = if state == STATE_NOTIFY {
                "Notify"
            } else {
                CHECKED_MANUAL_STATE
            };
            let mut lines = out.lines().map(str::trim);
            let link_state = format!("<xr:State>{label}</xr:State>");
            for expected in [
                "<xr:Property>ExtendedConfigurationObject</xr:Property>",
                link_state.as_str(),
                "<xr:Property>Form</xr:Property>",
                "<xr:State>Extended</xr:State>",
            ] {
                assert!(lines.any(|line| line == expected), "{out}");
            }
        }
    }

    #[test]
    fn catalog_default_object_form_keeps_its_value_beside_the_module() {
        use ibcmd_format_schema::extension_properties::guid_for;
        let id = "e3000000-0000-4000-8000-000000000002";
        let guid = |name| guid_for("Catalog", name).unwrap();
        for version in ["2.20", "2.21", "2.22"] {
            let manual = version == "2.22";
            let mut adopted = header(
                id,
                &[
                    EXTENDED_OBJECT,
                    (guid("ObjectModule"), STATE_EXTENDED),
                    (
                        guid("CodeLength"),
                        if manual { STATE_RECORDED } else { STATE_NOTIFY },
                    ),
                    (guid("DefaultObjectForm"), STATE_EXTENDED),
                ],
            );
            if manual {
                adopted
                    .manual_check_properties
                    .push(guid("CodeLength").into());
            }
            let xml = format!(
                "<MetaDataObject version=\"{version}\">\r\n\t<Catalog uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>C</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<CodeLength>9</CodeLength>\r\n\t\t\t<DefaultObjectForm>Catalog.C.Form.F</DefaultObjectForm>\r\n\t\t</Properties>\r\n\t</Catalog>\r\n</MetaDataObject>"
            );
            let out = project_object_xml(&xml, &context(adopted)).unwrap();
            assert!(out.contains("<DefaultObjectForm>Catalog.C.Form.F</DefaultObjectForm>"));
            assert!(!out.contains("<xr:Property>DefaultObjectForm</xr:Property>"));
            let mut lines = out.lines();
            for name in ["CodeLength", "ObjectModule"] {
                let expected = format!("<xr:Property>{name}</xr:Property>");
                assert!(lines.any(|line| line.trim() == expected));
            }
        }
    }

    #[test]
    fn v4_scalar_states_follow_designer_properties_across_kinds() {
        use ibcmd_format_schema::extension_properties::guid_for;
        let id = "ec474baa-f0cd-5632-89fa-f3f111593568";
        for (kind, names, state) in [
            ("Catalog", ["CodeLength", "DescriptionLength"], STATE_NOTIFY),
            (
                "Catalog",
                ["CodeLength", "DescriptionLength"],
                STATE_RECORDED,
            ),
            ("CommonModule", ["Global", "Server"], STATE_RECORDED),
        ] {
            let [first, second] = names;
            let [a, b] = names.map(|name| guid_for(kind, name).unwrap());
            let mut adopted = header(id, &[(b, state), EXTENDED_OBJECT, (a, state)]);
            if state == STATE_RECORDED {
                adopted.manual_check_properties = vec![b.into(), a.into()];
            }
            let xml = format!(
                "<MetaDataObject version=\"2.22\">\r\n\t<{kind} uuid=\"{id}\">\r\n\t\t<InternalInfo/>\r\n\t\t<Properties>\r\n\t\t\t<Name>Example</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<{first}/>\r\n\t\t\t<{second}/>\r\n\t\t</Properties>\r\n\t</{kind}>\r\n</MetaDataObject>"
            );
            let out = project_object_xml(&xml, &context(adopted)).unwrap();
            let order = out
                .lines()
                .filter_map(|line| line.trim().strip_prefix("<xr:Property>"))
                .filter_map(|line| line.strip_suffix("</xr:Property>"))
                .collect::<Vec<_>>();
            assert_eq!(order, names);
        }
    }

    #[test]
    fn v4_mixed_checks_and_notifications_precede_the_predefined_block() {
        use ibcmd_format_schema::extension_properties::guid_for;
        let id = "ec474baa-f0cd-5632-89fa-f3f111593568";
        let guid = |name| guid_for("Catalog", name).unwrap();
        let mut adopted = header(
            id,
            &[
                (guid("DescriptionLength"), STATE_EXTENDED),
                EXTENDED_OBJECT,
                (guid("Hierarchical"), STATE_RECORDED),
                (guid("CodeLength"), STATE_NOTIFY),
                (guid("CodeType"), STATE_RECORDED),
                (guid("Predefined"), STATE_EXTENDED),
            ],
        );
        adopted.manual_check_properties =
            vec![guid("Hierarchical").into(), guid("CodeType").into()];
        let xml = format!(
            "<MetaDataObject version=\"2.22\">\r\n\t<Catalog uuid=\"{id}\">\r\n\t\t<Properties>\r\n\t\t\t<Name>C</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<Hierarchical>false</Hierarchical>\r\n\t\t\t<CodeLength>15</CodeLength>\r\n\t\t\t<DescriptionLength>50</DescriptionLength>\r\n\t\t\t<CodeType>String</CodeType>\r\n\t\t</Properties>\r\n\t</Catalog>\r\n</MetaDataObject>"
        );
        let out = project_object_xml(&xml, &context(adopted)).unwrap();
        let mut lines = out.lines();
        for name in [
            "Hierarchical",
            "CodeLength",
            "DescriptionLength",
            "CodeType",
            "Predefined",
        ] {
            let expected = format!("<xr:Property>{name}</xr:Property>");
            assert!(lines.any(|line| line.trim() == expected), "{out}");
        }
    }

    #[test]
    fn length_properties_project_extended_and_notify_states_in_platform_order() {
        const ID: &str = "ec474baa-f0cd-5632-89fa-f3f111593568";
        let cat_xml = format!(
            "<MetaDataObject>\r\n\t<Catalog uuid=\"{ID}\">\r\n\t\t<InternalInfo/>\r\n\t\t<Properties>\r\n\t\t\t<Name>C</Name>\r\n\t\t\t<Comment/>\r\n\t\t\t<CodeLength>15</CodeLength>\r\n\t\t\t<DescriptionLength>50</DescriptionLength>\r\n\t\t</Properties>\r\n\t</Catalog>\r\n</MetaDataObject>"
        );
        let code_guid =
            ibcmd_format_schema::extension_properties::guid_for("Catalog", "CodeLength")
                .expect("Catalog.CodeLength");
        let desc_guid =
            ibcmd_format_schema::extension_properties::guid_for("Catalog", "DescriptionLength")
                .expect("Catalog.DescriptionLength");
        let predef_guid =
            ibcmd_format_schema::extension_properties::guid_for("Catalog", "Predefined")
                .expect("Catalog.Predefined");

        let extended = project_object_xml(
            &cat_xml,
            &context(header(
                ID,
                &[
                    EXTENDED_OBJECT,
                    (predef_guid, STATE_EXTENDED),
                    (desc_guid, STATE_EXTENDED),
                    (code_guid, STATE_EXTENDED),
                ],
            )),
        )
        .unwrap();
        let code_pos = extended
            .find("<xr:Property>CodeLength</xr:Property>")
            .unwrap();
        let desc_pos = extended
            .find("<xr:Property>DescriptionLength</xr:Property>")
            .unwrap();
        let predef_pos = extended
            .find("<xr:Property>Predefined</xr:Property>")
            .unwrap();
        assert!(code_pos < desc_pos && desc_pos < predef_pos, "{extended}");

        let notify = project_object_xml(
            &cat_xml,
            &context(header(
                ID,
                &[
                    EXTENDED_OBJECT,
                    (code_guid, STATE_NOTIFY),
                    (desc_guid, STATE_NOTIFY),
                ],
            )),
        )
        .unwrap();
        assert!(notify.contains("<CodeLength>15</CodeLength>"), "{notify}");
        assert!(
            notify.contains("<DescriptionLength>50</DescriptionLength>"),
            "{notify}"
        );
        assert!(
            notify.contains(
                "<xr:Property>CodeLength</xr:Property>\r\n\t\t\t\t<xr:State>Notify</xr:State>"
            ),
            "{notify}"
        );
        assert!(
            notify.contains(
                "<xr:Property>DescriptionLength</xr:Property>\r\n\t\t\t\t<xr:State>Notify</xr:State>"
            ),
            "{notify}"
        );
    }
}
