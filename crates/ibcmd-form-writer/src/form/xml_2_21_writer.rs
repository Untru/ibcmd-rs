//! The 2.21 writer pass for platform 8.5 forms: what the members 8.5 appends
//! say, applied to the XML the 8.3.27 codec wrote for the down-converted body
//! (see `layout_8_5_1`).
//!
//! Every rule below is a total function over the 8.5.1.1150 BSP native tree
//! (`F:/ibcmd/lab/v85/tools/factfind.py`): for every attributable item of the
//! named kinds the member reads the listed code exactly when the platform
//! writes the listed element value. A code a rule does not list refuses the
//! form instead of writing a guessed spelling.

use anyhow::{Context, Result, anyhow, bail};
use ibcmd_form_schema::{
    FormRootChildItemsTitleLocationSchema, FormTableHierarchyPanelLocationSchema,
    FormTableMarkRequiredCompleteSchema,
};
use ibcmd_format_schema::form_v85_rules::{
    COMPLEX_SETTINGS_VIEW_MODE_TYPE_UUID as COMPLEX_SETTINGS_VIEW_MODE_TYPE, FACT_OBJECT_RULES,
    FACT_RULES, FactObject, FactSource,
};
use ibcmd_format_schema::form_v85_slots::{self as rules, SERVER_BEHAVIOR};
use ibcmd_schema::form_slots;
pub use ibcmd_xml::{XmlEditElement as XmlElement, XmlEdits};

use ibcmd_form_body::layout_8_5_1::{
    FormFactsV8_5_1, FormItemFactsV8_5_1, Node, group_event_name_8_5_1,
};

pub(super) mod slots {
    //! Extensions to the paired-corpus facts for whole managed forms.
    //! The isolated scalar domains coincide on both builds. XML 2.22 also
    //! isolates two structured TextColor properties handled by the colour codec.
    use std::borrow::Cow;

    use anyhow::{Result, bail};
    use ibcmd_schema::form_slots::{Build, Property};

    pub(crate) fn property(tag: &str, name: &str) -> Option<&'static Property> {
        Build::V851.property(tag, name)
    }

    pub(crate) fn scalar_xml(tag: &str, name: &str, code: &str) -> Result<Option<&'static str>> {
        let Some(spec) = property(tag, name) else {
            bail!("no 8.5 scalar measurement for {tag}.{name}");
        };
        if let Some(xml) = spec.xml(code) {
            return Ok(Some(xml));
        }
        if spec.code_or_default(None) == Some(code) {
            return Ok(None);
        }
        bail!("{tag}.{name} has unknown 8.5 code {code}")
    }

    // A numeric probe identifies the XML type. Only enum probes supply codes.
    pub(crate) fn number(tag: &str, name: &str, value: &str) -> Result<Option<u32>> {
        if property(tag, name).is_some_and(|spec| spec.number_probe.is_some()) {
            let Ok(number) = value.trim_ascii().parse::<u32>() else {
                bail!("Form <{tag}> <{name}> requires an unsigned 32-bit integer");
            };
            return Ok(Some(number));
        }
        Ok(None)
    }

    // Merge insertion anchors without reordering any existing siblings. The
    // native field header precedes the kind-specific options on all 20 kinds.
    pub(crate) fn child_order(tag: &str) -> Option<Cow<'static, [&'static str]>> {
        let base = ibcmd_format_schema::form_xml_order::child_order_2_21(tag);
        let Some(properties) = Build::V854.controls().get(tag) else {
            if tag == ibcmd_form_schema::measured_order::TOOLTIP {
                return ibcmd_form_schema::measured_order::modern(tag, base, std::iter::empty());
            }
            return base;
        };
        ibcmd_form_schema::measured_order::modern(tag, base, properties.keys().map(String::as_str))
    }
}

pub const FIELD_TAGS: &[&str] = ibcmd_format_schema::form_v85_rules::FORM_FIELD_TAGS;

/// The base form of an adopted form: a document of its own, written and passed
/// by its own facts before the form's writer encloses it
/// (`form_extension::form_adoption`), so no rule of the form's own pass reaches
/// what is under it. Its items number the same ids as the form's (fixture
/// `v85_extension/adopted_form_events`).
const BASE_FORM: &str = "BaseForm";

/// Applies queued edits using the XML 2.21 managed-form child order table.
pub fn finish_xml_2_21_edits(edits: XmlEdits<'_>) -> Result<String> {
    edits
        .finish_with_order(ibcmd_format_schema::form_xml_order::child_order_2_21)
        .map_err(Into::into)
}

fn fact_object_xml(
    object: FactObject,
    element: &str,
    node: &Node,
    object_refs: &std::collections::BTreeMap<String, String>,
    payload: &mut Option<(String, Vec<u8>)>,
) -> Result<Option<String>> {
    let text = node.to_text();
    Ok(match object {
        FactObject::EmptyItemReference => match text.as_str() {
            ibcmd_form_schema::EmptyFormString::ABSENT_ID => None,
            ibcmd_form_schema::EmptyFormString::EMPTY_ID => Some(
                ibcmd_form_schema::typed_value_xml("", element, "xs:string", ""),
            ),
            _ => bail!("unsupported {element} reference"),
        },
        FactObject::StringKey => {
            let key = crate::parse_1c_quoted_string(&text)
                .with_context(|| format!("invalid {element}"))?;
            (!key.is_empty()).then(|| {
                ibcmd_form_schema::format_form_scalar_xml_line(
                    0,
                    element,
                    &ibcmd_1c_text::escape_xml_element_text(&key),
                )
            })
        }
        FactObject::Color => {
            if text == "{3,4,{0}}" {
                return Ok(None);
            }
            let value = ibcmd_form_body::form_body::parse_form_control_color(&text, object_refs)
                .ok_or_else(|| anyhow!("<{element}>: unreadable 8.5 colour {text}"))?;
            Some(format!("<{element}>{value}</{element}>\r\n"))
        }
        FactObject::Picture => {
            if text.starts_with("{4,0,{0},") {
                return Ok(None);
            }
            if let Some((reference, load_transparent)) =
                ibcmd_form_body::form_body::parse_form_child_item_picture_value(&text, object_refs)
            {
                return Ok(Some(
                    ibcmd_form_body::form_body::format_form_picture_element(
                        element,
                        Some(&reference),
                        None,
                        load_transparent,
                        None,
                        0,
                    ),
                ));
            }
            // An inline picture: the element names the file the platform
            // writes beside the form (`Items/<item>/<element>.<ext>`).
            let (file_name, load_transparent, transparent_pixel, content) =
                ibcmd_form_body::form_body::parse_form_embedded_picture_payload(&text, element)
                    .ok_or_else(|| anyhow!("<{element}>: unreadable 8.5 picture {text}"))?;
            let xml = ibcmd_form_body::form_body::format_form_picture_element(
                element,
                None,
                Some(&file_name),
                load_transparent,
                transparent_pixel,
                0,
            );
            *payload = Some((file_name, content));
            Some(xml)
        }
        FactObject::Localized => {
            if text == "{1,0}" {
                return Ok(None);
            }
            let values = ibcmd_form_body::form_body::parse_form_localized_strings(&text);
            if values.is_empty() {
                bail!("<{element}>: unreadable 8.5 localized string {text}");
            }
            Some(ibcmd_form_body::form_body::format_form_localized_section(
                element, &values, 0,
            ))
        }
    })
}

fn fact_node<'f>(
    source: FactSource,
    facts: &'f FormFactsV8_5_1,
    item: Option<&'f FormItemFactsV8_5_1>,
    command: Option<&'f [Node]>,
) -> Result<Option<&'f Node>> {
    Ok(match source {
        FactSource::Root(index) => facts.root_tail.get(index),
        FactSource::Item(revision, index) => match item {
            Some(item) if item.revision == revision => Some(
                item.tail
                    .get(index)
                    .ok_or_else(|| anyhow!("8.5 item record appends no member {index}"))?,
            ),
            _ => None,
        },
        FactSource::Bag(revision, index) => match item {
            Some(item)
                if item.bag_revision.as_deref() == Some(revision)
                    || ibcmd_format_schema::form::matches_picture_bag(
                        revision,
                        item.bag_revision.as_deref(),
                        item.kind.as_deref(),
                    ) =>
            {
                Some(
                    item.bag_tail
                        .get(index)
                        .ok_or_else(|| anyhow!("8.5 property bag appends no member {index}"))?,
                )
            }
            _ => None,
        },
        FactSource::BagMember(revision, index) => match item {
            Some(item) if item.bag_revision.as_deref() == Some(revision) => Some(
                item.bag
                    .get(index)
                    .ok_or_else(|| anyhow!("8.5 property bag has no member {index}"))?,
            ),
            _ => None,
        },
        FactSource::ItemPair(..) => bail!("expected a single member instead of a pair"),
        FactSource::ItemMember(revision, index) => match item {
            Some(item) if item.revision == revision => Some(
                index
                    .checked_add(item.prefix_offset)
                    .and_then(|slot| item.record.get(slot))
                    .ok_or_else(|| anyhow!("8.5 item record has no member {index}"))?,
            ),
            _ => None,
        },
        FactSource::Command(index) => match command {
            Some(tail) => Some(
                tail.get(index)
                    .ok_or_else(|| anyhow!("8.5 form command appends no member {index}"))?,
            ),
            None => None,
        },
    })
}

/// `ComplexSettingsViewMode`: member 58 of the 8.5 table record holds the
/// value `{"#",<type>,<index>}` on exactly the three BSP tables that bind a
/// `*.UserSettings` path, each writing `Show` for index 0; every other table
/// keeps an unrelated member there and writes nothing.
fn apply_complex_settings_view_mode(
    edits: &mut XmlEdits<'_>,
    table: usize,
    item: &FormItemFactsV8_5_1,
) -> Result<()> {
    let record = item
        .record
        .get(item.prefix_offset..)
        .context("invalid ComplexSettingsViewMode prefix")?;
    let stored = match record.get(rules::TABLE_COMPLEX_SETTINGS_MEMBER) {
        Some(Node::List(members))
            if members.len() == 3
                && members[0].as_leaf() == Some("\"#\"")
                && members[1].as_leaf() == Some(COMPLEX_SETTINGS_VIEW_MODE_TYPE) =>
        {
            Some(members)
        }
        _ => None,
    };
    let Some(members) = stored else {
        // A table of a composer's user settings that stores no mode of its
        // own still writes `Show`: ERP 2.6.1 exported by 8.5.1.1529 writes
        // it on all 28 tables bound to a `*.UserSettings` path and on no
        // other, three of which keep no member 58 value
        // (`ПомощникПереносаОперацийВРесурсныеСпецификации/ФормаПроизвольныйОтбор`).
        return show_user_settings_mode(edits, table);
    };
    let value = match members[2].as_leaf() {
        Some("0") => "Show",
        other => bail!("<Table> ComplexSettingsViewMode: unknown 8.5 code {other:?}"),
    };
    for child in edits.direct_children(table, "ComplexSettingsViewMode") {
        edits.remove(child);
    }
    edits.insert_child(
        table,
        "ComplexSettingsViewMode",
        &format!("<ComplexSettingsViewMode>{value}</ComplexSettingsViewMode>\r\n"),
    )?;
    Ok(())
}

/// A usual group's event record, the member its 8.5 property bag appends:
/// `{<count>,(<id>,"<handler>")*,1,0,(<id>,0,1)*}`, or `{0,1,0}` for none.
fn apply_group_events(
    edits: &mut XmlEdits<'_>,
    group: usize,
    node: &Node,
    adoption: Option<&ibcmd_form_body::FormAdoption>,
) -> Result<()> {
    let Node::List(members) = node else {
        bail!("<UsualGroup> events: the 8.5 member is not a tuple");
    };
    if members
        .iter()
        .map(Node::as_leaf)
        .eq([Some("0"), Some("1"), Some("0")])
    {
        return Ok(());
    }
    let record = node.to_text();
    let bindings = ibcmd_form_body::parse_form_event_block(&record)
        .ok_or_else(|| anyhow!("<UsualGroup> events: unexpected 8.5 record {record}"))?;
    let mut events = Vec::new();
    for binding in bindings {
        if binding.handler.is_empty() {
            continue;
        }
        let name = group_event_name_8_5_1(&binding.event)
            .ok_or_else(|| anyhow!("<UsualGroup> events: unknown 8.5 event {}", binding.event))?;
        events.push(ibcmd_form_body::form_body::FormBodyEvent {
            name: name.to_owned(),
            handler: binding.handler,
            stored_code: Some(binding.code),
            call_type: None,
        });
    }
    if let Some(adoption) = adoption {
        let owner = element_name(edits, group)
            .ok_or_else(|| anyhow!("the group owning the event block has no name"))?;
        adoption.mark_events(&owner, &mut events);
    }
    let body = ibcmd_form_body::form_body::format_form_events_xml(&events, 0);
    for child in edits.direct_children(group, "Events") {
        edits.remove(child);
    }
    edits.insert_child(group, "Events", &body)?;
    Ok(())
}
/// The picture 8.5 appends to a choice-list value: written after the value's
/// own `<Value>`, in document order of the values (8.5.1.1150 BSP: 17
/// pictures over 4 forms). A body whose values the written XML does not
/// match one for one refuses rather than pairing them on a guess.
fn apply_choice_value_pictures(
    edits: &mut XmlEdits<'_>,
    facts: &FormFactsV8_5_1,
    object_refs: &std::collections::BTreeMap<String, String>,
) -> Result<()> {
    let is_empty = |node: &Node| node.to_text().starts_with("{4,0,{0},");
    if facts.choice_value_pictures.iter().all(&is_empty) {
        return Ok(());
    }
    let values = edits
        .elements
        .iter()
        .enumerate()
        .filter(|(index, element)| {
            element.tag == "xr:Value"
                && !edits.within(*index, BASE_FORM)
                && edits.xml[element.open_start..element.line_end]
                    .split('>')
                    .next()
                    .is_some_and(|open| open.contains("xsi:type=\"FormChoiceListDesTimeValue\""))
        })
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    if values.len() != facts.choice_value_pictures.len() {
        bail!(
            "8.5 choice-list values carry pictures, and the written XML has {} values for {} stored",
            values.len(),
            facts.choice_value_pictures.len()
        );
    }
    for (value, picture) in values.into_iter().zip(&facts.choice_value_pictures) {
        if is_empty(picture) {
            continue;
        }
        let text = picture.to_text();
        let (reference, load_transparent) =
            ibcmd_form_body::form_body::parse_form_child_item_picture_value(&text, object_refs)
                .ok_or_else(|| anyhow!("unreadable 8.5 choice-list value picture {text}"))?;
        let anchor = edits
            .direct_children(value, "Value")
            .last()
            .copied()
            .ok_or_else(|| anyhow!("a written choice-list value has no <Value>"))?;
        let body = ibcmd_form_body::form_body::format_form_picture_element(
            "Picture",
            Some(&reference),
            None,
            load_transparent,
            None,
            0,
        );
        edits.insert_after(anchor, &body);
    }
    Ok(())
}

/// The `name` attribute of a written element's opening tag.
pub fn element_name(edits: &XmlEdits<'_>, element: usize) -> Option<String> {
    let open = edits.elements[element].open_start;
    let tag_end = edits.xml[open..].find('>')? + open;
    let inner = &edits.xml[open..tag_end];
    let at = inner.find(" name=\"")? + 7;
    let end = inner[at..].find('"')? + at;
    Some(
        inner[at..end]
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_rules(
    edits: &mut XmlEdits<'_>,
    element: usize,
    facts: &FormFactsV8_5_1,
    item: Option<&FormItemFactsV8_5_1>,
    command: Option<&[Node]>,
    object_refs: &std::collections::BTreeMap<String, String>,
    adoption: Option<&ibcmd_form_body::FormAdoption>,
    assets: &mut Vec<ibcmd_form_body::FormItemAsset>,
    writes_picture_color: bool,
) -> Result<()> {
    let tag = edits.elements[element].tag.clone();
    if let Some(item) = item {
        for &(index, default) in rules::unprojected_item_defaults(&item.revision) {
            if let Some(node) = item.tail.get(index)
                && node.as_leaf() != Some(default)
            {
                bail!(
                    "unwritten item revision {} tail member {index}",
                    item.revision
                );
            }
        }
        let bag = item.bag_revision.as_deref();
        for (index, &default) in
            rules::unprojected_bag_defaults(&item.revision, item.kind.as_deref(), bag)
                .iter()
                .enumerate()
        {
            if let Some(node) = item.bag_tail.get(index)
                && node.as_leaf() != Some(default)
            {
                bail!(
                    "unwritten property bag {} tail member {index}",
                    bag.unwrap_or_default()
                );
            }
        }
    }
    let read = |source, property: &str| {
        fact_node(source, facts, item, command).with_context(|| format!("<{property}>"))
    };
    for rule in FACT_OBJECT_RULES {
        if !rule.tags.contains(&tag.as_str()) {
            continue;
        }
        if rule.object == FactObject::Color {
            // Native 8.5.1.1621 pairs PictureColor with TextColor. Native
            // 8.5.4.2145 omits it, even for an 8.5.1 property bag.
            for child in edits.direct_children(element, rule.element) {
                edits.remove(child);
            }
            if writes_picture_color {
                let text_color = child_text(edits, element, "TextColor")?;
                let stored = read(rule.source, rule.element)?;
                // When 8.5.1 reads the newer decoration it uses the last
                // colour in the bag for both XML values (raw-85x, E16).
                if tag == rules::PICTURE_DECORATION
                    && item.and_then(|f| f.bag_revision.as_deref())
                        == Some(rules::DECORATION_BAG_2_22)
                {
                    let Some(colour) = stored else {
                        bail!("missing PictureColor");
                    };
                    if colour.to_text() != rules::BLACK_COLOR {
                        bail!("unexpected revision 8 PictureColor");
                    }
                    if let Some((child, _)) = text_color {
                        edits.remove(child);
                    }
                    for name in ["TextColor", rule.element] {
                        add_simple(edits, element, name, "#000000")?;
                    }
                    continue;
                }
                if let Some(node) = stored
                    && fact_object_xml(rule.object, rule.element, node, object_refs, &mut None)?
                        .is_some()
                    && text_color.is_none()
                {
                    bail!("{tag} has stored {} without TextColor", rule.element);
                }
                if let Some((_, text)) = text_color {
                    add_simple(edits, element, rule.element, text)?;
                }
            }
            continue;
        }
        let Some(node) = read(rule.source, rule.element)? else {
            continue;
        };
        let mut payload = None;
        let body = fact_object_xml(rule.object, rule.element, node, object_refs, &mut payload)
            .map_err(|error| anyhow!("<{tag}> {error}"))?;
        if let Some((file_name, content)) = payload {
            let item_name = element_name(edits, element)
                .ok_or_else(|| anyhow!("inline <{}> has no owner name", rule.element))?;
            assets.push(ibcmd_form_body::FormItemAsset {
                item_name,
                file_name,
                content,
            });
        }
        for child in edits.direct_children(element, rule.element) {
            edits.remove(child);
        }
        if let Some(body) = body {
            edits.insert_child(element, rule.element, &body)?;
        }
    }
    if tag == FormRootChildItemsTitleLocationSchema::FORM_XML_NAME && !facts.root_tail.is_empty() {
        let schema = FormRootChildItemsTitleLocationSchema::from_raw_layout(facts.root_tail.len());
        if schema.is_none() {
            bail!("unsupported Form trailer for ChildItemsTitleLocation");
        }
    }
    if let Some(item) = item {
        match tag.as_str() {
            tag if tag == FormTableHierarchyPanelLocationSchema::TABLE_XML_NAME
                && item.revision == FormTableHierarchyPanelLocationSchema::REVISION =>
            {
                let hierarchy_schema = FormTableHierarchyPanelLocationSchema::from_raw_layout(
                    &item.revision,
                    item.tail.len(),
                );
                let mark_required_schema = FormTableMarkRequiredCompleteSchema::from_raw_layout(
                    &item.revision,
                    item.tail.len(),
                );
                if hierarchy_schema.is_none() || mark_required_schema.is_none() {
                    bail!(
                        "unsupported Table trailer for HierarchyPanelLocation and MarkRequiredComplete"
                    );
                }
                apply_complex_settings_view_mode(edits, element, item)?
            }
            "UsualGroup" if item.bag_revision.as_deref() == Some("38") => {
                if let Some(node) = item.bag_tail.get(4) {
                    apply_group_events(edits, element, node, adoption)?;
                }
            }
            _ => {}
        }
    }
    for (name, source) in rules::scalars(&tag) {
        let Some(node) = read(source, name)? else {
            continue;
        };
        let code = node
            .as_leaf()
            .ok_or_else(|| anyhow!("{tag}.{name} is not scalar"))?;
        for child in edits.direct_children(element, name) {
            edits.remove(child);
        }
        if let Some(number) = slots::number(&tag, name, code)? {
            if number != rules::OMITTED_DIMENSION {
                add_simple(edits, element, name, &number.to_string())?;
            }
        } else if let Some(value) = slots::scalar_xml(&tag, name, code)? {
            add_simple(edits, element, name, value)?;
        }
    }
    if let Some(item) = item {
        if item.revision == rules::FIELD_REVISION
            && FIELD_TAGS.contains(&tag.as_str())
            && let Some((child, value)) = child_text(edits, element, SERVER_BEHAVIOR)?
        {
            // Both modern exports repeat the one field member three times.
            edits.remove(child);
            for _ in 0..3 {
                add_simple(edits, element, SERVER_BEHAVIOR, value)?;
            }
        }
        if tag == rules::INPUT_TAG && item.bag_revision.as_deref() == Some(rules::INPUT_BAG) {
            emit_multiple_values_picture(edits, element, item, object_refs, assets)
                .context(rules::MULTIPLE_PICTURE)?;
        }
    }
    for rule in FACT_RULES {
        if !rule.tags.contains(&tag.as_str()) {
            continue;
        }
        let code = match rule.source {
            FactSource::ItemPair(revision, first, second) => {
                let first = read(FactSource::Item(revision, first), rule.element)?;
                let second = read(FactSource::Item(revision, second), rule.element)?;
                match (
                    first.and_then(Node::as_leaf),
                    second.and_then(Node::as_leaf),
                ) {
                    (Some(first), Some(second)) => format!("{first}|{second}"),
                    (None, None) => continue,
                    _ => bail!(
                        "<{tag}> {}: the 8.5 member pair is not scalar",
                        rule.element
                    ),
                }
            }
            source => {
                let Some(node) = read(source, rule.element)? else {
                    continue;
                };
                node.as_leaf()
                    .ok_or_else(|| {
                        anyhow!("<{tag}> {}: the 8.5 member is not a scalar", rule.element)
                    })?
                    .to_owned()
            }
        };
        let code = code.as_str();
        let value = match rule
            .values_for(&tag)
            .iter()
            .find(|entry| entry.brace == code)
        {
            Some(entry) => entry.xml,
            None => slots::scalar_xml(&tag, rule.element, code)?,
        };
        for old in std::iter::once(rule.element).chain(rule.replaces.iter().copied()) {
            for child in edits.direct_children(element, old) {
                edits.remove(child);
            }
        }
        if let Some(value) = value {
            // The one element of the table that 2.21 writes typed.
            let open = match rule.element {
                "WindowViewMode" => "WindowViewMode xsi:type=\"lf:FormWindowViewMode\"",
                element => element,
            };
            edits.insert_child(
                element,
                rule.element,
                &format!("<{open}>{value}</{0}>\r\n", rule.element),
            )?;
        }
    }
    // The appended importance member says `Main` exactly for the default button
    // (88 buttons of the БСП 8.5 ServiceDesk extension, none of them the other
    // way round), while the 8.3.27 slot that also says so is set on six of the
    // eight default buttons and left `0` on two.
    if ibcmd_form_schema::FormButtonCommonSchema::is_item_tag(&tag)
        && read(rules::BUTTON_IMPORTANCE, "ButtonImportance")?.and_then(Node::as_leaf) == Some("0")
        && edits.direct_children(element, "DefaultButton").is_empty()
    {
        edits.insert_child(
            element,
            "DefaultButton",
            "<DefaultButton>true</DefaultButton>\r\n",
        )?;
    }
    Ok(())
}

fn emit_multiple_values_picture(
    edits: &mut XmlEdits<'_>,
    element: usize,
    item: &FormItemFactsV8_5_1,
    object_refs: &std::collections::BTreeMap<String, String>,
    assets: &mut Vec<ibcmd_form_body::FormItemAsset>,
) -> Result<()> {
    let Some(Node::List(block)) = item.bag.get(form_slots::MULTIPLE_VALUES_BLOCK) else {
        bail!("missing multiple-value settings");
    };
    if matches!(block.as_slice(), [node] if node.as_leaf() == Some(form_slots::INACTIVE_BLOCK)) {
        return Ok(());
    }
    let fields: Vec<_> = block.iter().map(|n| n.as_leaf().unwrap_or("")).collect();
    if !form_slots::is_multiple_values_tuple(&fields) {
        bail!("unknown multiple-value settings");
    }
    let name = rules::MULTIPLE_PICTURE;
    let mut payload = None;
    let picture = block
        .get(form_slots::MULTIPLE_VALUES_PICTURE)
        .context("missing picture member")?;
    if let Some(body) = fact_object_xml(
        FactObject::Picture,
        name,
        picture,
        object_refs,
        &mut payload,
    )? {
        if let Some((file_name, content)) = payload {
            let item_name = element_name(edits, element)
                .ok_or_else(|| anyhow!("anonymous InputField with an inline picture"))?;
            assets.push(ibcmd_form_body::FormItemAsset {
                item_name,
                file_name,
                content,
            });
        }
        edits.insert_child(element, name, &body)?;
    }
    Ok(())
}

/// The value of a written one-line element `<Tag ...>value</Tag>`.
pub fn simple_text<'x>(edits: &XmlEdits<'x>, element: usize) -> Option<&'x str> {
    let element = &edits.elements[element];
    if element.self_closing {
        return Some("");
    }
    let line = &edits.xml[element.open_start..element.line_end];
    let open_end = line.find('>')? + 1;
    let close = line[open_end..].find("</")? + open_end;
    let value = &line[open_end..close];
    (!value.contains('<')).then_some(value)
}

/// The value of the one direct child `tag` of `parent`, when it is a
/// one-line element.
pub fn child_text<'x>(
    edits: &XmlEdits<'x>,
    parent: usize,
    tag: &str,
) -> Result<Option<(usize, &'x str)>> {
    let children = edits.direct_children(parent, tag);
    match children.as_slice() {
        [] => Ok(None),
        [child] => {
            let value = simple_text(edits, *child).ok_or_else(|| {
                anyhow!(
                    "<{tag}> of <{}> is not a one-line element",
                    edits.elements[parent].tag
                )
            })?;
            Ok(Some((*child, value)))
        }
        _ => bail!("<{}> writes <{tag}> twice", edits.elements[parent].tag),
    }
}

fn add_simple(edits: &mut XmlEdits<'_>, parent: usize, tag: &str, value: &str) -> Result<()> {
    edits.insert_child(parent, tag, &format!("<{tag}>{value}</{tag}>\r\n"))?;
    Ok(())
}

/// The 2.21 reading of a form body still in the 8.3.27 layout.
///
/// Delegated to the canonical `FormIr` migration (`ibcmd_ir::form_xml_codec::upgrade_form_xml_2_20_to_2_21`
/// -> `ibcmd_ir::migrate::migrate_form`), preserving fail-closed evidence checks
/// and XML 2.21 child ordering.
pub fn apply_xml_2_21_upgrade_defaults(xml: String) -> Result<String> {
    ibcmd_ir::form_xml_codec::upgrade_form_xml_2_20_to_2_21(
        &xml,
        ibcmd_format_schema::form_xml_order::child_order_2_21,
    )
}

/// `ComplexSettingsViewMode` `Show` on a table bound to a settings
/// composer's user settings (`*.UserSettings`) that names no mode.
fn show_user_settings_mode(edits: &mut XmlEdits<'_>, table: usize) -> Result<()> {
    let user_settings = child_text(edits, table, "DataPath")?
        .is_some_and(|(_, path)| path.ends_with(".UserSettings"));
    if user_settings && child_text(edits, table, "ComplexSettingsViewMode")?.is_none() {
        add_simple(edits, table, "ComplexSettingsViewMode", "Show")?;
    }
    Ok(())
}

fn omit_automatic_button_background(edits: &mut XmlEdits<'_>, button: usize) -> Result<()> {
    if let Some((child, "auto")) = child_text(edits, button, "BackColor")? {
        edits.remove(child);
    }
    Ok(())
}

/// An 8.5 button record whose `ButtonImportance` member holds code `1` (no
/// importance of its own) on a default button: 8.5.1.1529 writes `Main`,
/// whereas 8.5.1.1150 writes nothing there. Applied when the build profile
/// declares `platform.form.default_button_importance`.
fn default_button_importance(
    edits: &mut XmlEdits<'_>,
    button: usize,
    item: &FormItemFactsV8_5_1,
) -> Result<()> {
    let own_importance = item.tail.get(5).and_then(Node::as_leaf);
    if edits.elements[button].tag != "Button"
        || item.revision != "34"
        || own_importance != Some("1")
    {
        return Ok(());
    }
    if child_text(edits, button, "ButtonImportance")?.is_none()
        && child_text(edits, button, "DefaultButton")?.is_some_and(|(_, value)| value == "true")
    {
        add_simple(edits, button, "ButtonImportance", "Main")?;
    }
    Ok(())
}

/// Applies to a written 8.5 `Form.xml` what the appended members say, and
/// returns the inline pictures those members carry (files beside the form).
/// `writes_default_button_importance`: the build writes `ButtonImportance`
/// `Main` on a default button whose record holds no importance of its own
/// (`PlatformSpec::writes_default_button_importance`).
pub fn apply_form_facts_8_5_1(
    xml: String,
    facts: &FormFactsV8_5_1,
    object_refs: &std::collections::BTreeMap<String, String>,
    adoption: Option<&ibcmd_form_body::FormAdoption>,
    writes_default_button_importance: bool,
) -> Result<(String, Vec<ibcmd_form_body::FormItemAsset>)> {
    apply_form_facts_for_dialect(
        xml,
        facts,
        object_refs,
        adoption,
        writes_default_button_importance,
        true,
    )
}

pub fn apply_form_facts_for_dialect(
    xml: String,
    facts: &FormFactsV8_5_1,
    object_refs: &std::collections::BTreeMap<String, String>,
    adoption: Option<&ibcmd_form_body::FormAdoption>,
    writes_default_button_importance: bool,
    writes_picture_color: bool,
) -> Result<(String, Vec<ibcmd_form_body::FormItemAsset>)> {
    let mut assets = Vec::new();
    let mut edits = XmlEdits::new(&xml).context("8.5 Form.xml")?;
    let root = edits.root()?;
    let refusal = |edits: &XmlEdits<'_>, element: usize, error: anyhow::Error| {
        let version = if writes_picture_color { "2.21" } else { "2.22" };
        let tag = &edits.elements[element].tag;
        let name = element_name(edits, element).unwrap_or_default();
        let id = edits.elements[element].id.as_deref().unwrap_or("-");
        anyhow!("{version} Form.xml <{tag}> {name} (id {id}) {error:#}")
    };
    apply_rules(
        &mut edits,
        root,
        facts,
        None,
        None,
        object_refs,
        adoption,
        &mut assets,
        writes_picture_color,
    )
    .map_err(|error| refusal(&edits, root, error))?;
    apply_choice_value_pictures(&mut edits, facts, object_refs)
        .context("Form.xml ChoiceList.Picture")?;
    match facts.root_scale.as_deref() {
        None | Some("100") => {}
        Some(scale) => {
            for child in edits.direct_children(root, "Scale") {
                edits.remove(child);
            }
            edits.insert_child(root, "Scale", &format!("<Scale>{scale}</Scale>\r\n"))?;
        }
    }
    // Items by id outside the attribute, command and parameter sections,
    // whose ids number different spaces; commands by id inside theirs.
    let mut items = Vec::new();
    let mut commands = Vec::new();
    for (index, element) in edits.elements.iter().enumerate() {
        let Some(id) = element.id.clone() else {
            continue;
        };
        if edits.within(index, BASE_FORM) {
            continue;
        }
        let mut section = None;
        let mut parent = element.parent;
        while let Some(ancestor) = parent {
            let tag = edits.elements[ancestor].tag.as_str();
            if matches!(
                tag,
                "Attributes" | "Commands" | "Parameters" | "CommandInterface"
            ) {
                section = Some(tag);
                break;
            }
            parent = edits.elements[ancestor].parent;
        }
        match section {
            None => items.push((index, id)),
            Some("Commands") if element.tag == "Command" => commands.push((index, id)),
            Some(_) => {}
        }
    }
    for (element, id) in items {
        if let Some(item) = facts.items.get(&id) {
            use ibcmd_form_schema::FormFieldSchema as Field;
            if item.revision == Field::MODERN_RECORD
                && item.kind.as_deref() == Some(Field::REPRESENTABLE_KIND)
            {
                if writes_picture_color || edits.elements[element].tag != Field::DOCUMENT_CODEC {
                    bail!("RepresentableDocumentField requires XML 2.22 and a document field");
                }
                edits.rename_in_output(element, Field::REPRESENTABLE)?;
            }
            apply_rules(
                &mut edits,
                element,
                facts,
                Some(item),
                None,
                object_refs,
                adoption,
                &mut assets,
                writes_picture_color,
            )
            .map_err(|error| refusal(&edits, element, error))?;
            if edits.elements[element].tag == Field::DOCUMENT_CODEC
                && let Some(border) = item.bag_tail.first()
                && border.to_text() != ibcmd_format_schema::form::DEFAULT_BORDER_8_3_BRACE
            {
                let Node::List(tuple) = border else {
                    bail!("invalid HTMLDocumentField.Border");
                };
                let [_, _, _, code, width, _, _] = tuple.as_slice() else {
                    bail!("unsupported HTMLDocumentField.Border tuple");
                };
                let style = code
                    .as_leaf()
                    .and_then(ibcmd_form_schema::FormControlBorderStyle::from_raw_code)
                    .context("unsupported HTMLDocumentField.Border style")?;
                let width = width
                    .as_leaf()
                    .filter(|raw| raw.parse::<u32>().is_ok())
                    .context("invalid HTMLDocumentField.Border width")?;
                let encoded =
                    ibcmd_form_native::format_native_control_border(Some(style.xml_value()), width)
                        .context("unsupported HTMLDocumentField.Border")?;
                let text = border.to_text();
                if text != encoded
                    && text != ibcmd_format_schema::form::ZERO_WIDTH_BORDER_WITH_APPEARANCE
                {
                    bail!("unsupported HTMLDocumentField.Border appearance");
                }
                edits.insert_child(element, "Border", &format!(
                    "<Border width=\"{width}\">\r\n\t<v8ui:style xsi:type=\"v8ui:ControlBorderType\">{}</v8ui:style>\r\n</Border>\r\n",
                    style.xml_value()
                ))?;
            }
            if ibcmd_form_schema::FormButtonColorSchema::omits_automatic_background_in_2_21(
                &edits.elements[element].tag,
                &item.revision,
            ) {
                omit_automatic_button_background(&mut edits, element)
                    .map_err(|error| refusal(&edits, element, error))?;
            }
            if writes_default_button_importance {
                default_button_importance(&mut edits, element, item)
                    .map_err(|error| refusal(&edits, element, error))?;
            }
        }
    }
    for (element, id) in commands {
        if let Some(tail) = facts.commands.get(&id) {
            apply_rules(
                &mut edits,
                element,
                facts,
                None,
                Some(tail),
                object_refs,
                adoption,
                &mut assets,
                writes_picture_color,
            )
            .map_err(|error| refusal(&edits, element, error))?;
        }
    }
    let xml = edits
        .finish_with_order(slots::child_order)
        .map_err(|error| anyhow!("8.5 Form.xml child order {error}"))?;
    Ok((xml, assets))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn button(name: &str, id: u32, extra: &str) -> String {
        format!(
            "\t\t<Button name=\"{name}\" id=\"{id}\">\r\n\
\t\t\t<Type>UsualButton</Type>\r\n{extra}\
\t\t\t<CommandName>Form.Command.{name}</CommandName>\r\n\
\t\t</Button>\r\n"
        )
    }

    fn form(buttons: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<Form xmlns=\"http://v8.1c.ru/8.3/xcf/logform\" version=\"2.21\">\r\n\
\t<ChildItems>\r\n{buttons}\t</ChildItems>\r\n</Form>"
        )
    }

    /// A button record of revision 34 whose appended importance member is `importance`.
    fn button_facts(importance: &str) -> FormItemFactsV8_5_1 {
        FormItemFactsV8_5_1 {
            revision: "34".to_owned(),
            // Members 0..=5 appended; member 5 is the importance.
            tail: (0..6)
                .map(|index| match index {
                    1 => Node::Leaf(ibcmd_format_schema::form::EMPTY_PICTURE_BRACE.to_owned()),
                    5 => Node::Leaf(importance.to_owned()),
                    _ => Node::Leaf("0".to_owned()),
                })
                .collect(),
            // The record ahead of them; its last member (51) is the
            // main-server-unavailable behavior.
            record: vec![Node::Leaf("0".to_owned()); 60],
            ..FormItemFactsV8_5_1::default()
        }
    }

    #[test]
    fn all_modern_siblings_together_follow_native_constraints() -> Result<()> {
        use ibcmd_schema::form_slots::Build;
        use std::collections::BTreeSet;

        // Each line is an ordered chain, independent of the other lines.
        // The transitive reduction retains every observed comparison without
        // imposing a tie-break on unrelated siblings. See form-slots-85.md.
        let cases = include_str!("native_sibling_order.txt").replace("\r\n", "\n");
        for (build, version) in [(Build::V851, "2.21"), (Build::V854, "2.22")] {
            let mut owners = BTreeSet::new();
            for case in cases.trim().split("\n\n") {
                let (header, chains) = case.split_once('\n').expect("owner and sibling chains");
                let (dialect, tag) = header.split_once(' ').expect("dialect and owner");
                if dialect != "*" && dialect != version {
                    continue;
                }
                assert!(owners.insert(tag), "{version} duplicate <{tag}>");
                let mut names: BTreeSet<_> = chains.split_ascii_whitespace().collect();
                let probes = build.controls().get(tag);
                if let Some(properties) = probes {
                    names.extend(properties.keys().map(String::as_str));
                }
                // Ordering only. These placeholders need no property values,
                // bindings or mutually exclusive control modes.
                let source = format!("<{tag}>\r\n</{tag}>");
                let mut edits = XmlEdits::new(&source)?;
                for &name in names.iter().rev() {
                    edits.insert_child(0, name, &format!("<{name}/>\r\n"))?;
                }
                let xml = edits.finish_with_order(slots::child_order)?;
                let result = XmlEdits::new(&xml)?;
                let ranks: BTreeMap<_, _> = result.elements[0]
                    .children
                    .iter()
                    .enumerate()
                    .map(|(i, &child)| (result.elements[child].tag.as_str(), i))
                    .collect();
                assert_eq!(ranks.len(), names.len(), "{version} <{tag}>");
                for chain in chains.lines() {
                    let path: Vec<_> = chain.split_ascii_whitespace().collect();
                    for pair in path.windows(2) {
                        assert!(
                            ranks[pair[0]] < ranks[pair[1]],
                            "{version} <{tag}> expected {} before {}",
                            pair[0],
                            pair[1]
                        );
                    }
                }
                // The isolated field sweeps supply these anchors even for
                // the four kinds absent from the native trees.
                if FIELD_TAGS.contains(&tag) {
                    for name in probes.expect("field sweep").keys() {
                        let rank = ranks[name.as_str()];
                        assert!(
                            ranks["DataPath"] < rank && rank < ranks["ContextMenu"],
                            "{version} <{tag}> {name} outside the field anchors"
                        );
                    }
                }
            }
            assert_eq!(owners.len(), build.controls().len() + 2);
            for tag in build.controls().keys() {
                assert!(owners.contains(tag.as_str()), "{version} missing <{tag}>");
            }
        }
        Ok(())
    }

    #[test]
    fn auto_edit_follows_the_column_header_footer_and_required_mark() -> Result<()> {
        let xml = concat!(
            "<InputField>\r\n",
            "\t<EditMode>EnterOnInput</EditMode>\r\n",
            "\t<ShowInHeader>false</ShowInHeader>\r\n",
            "\t<FooterDataPath>Rows</FooterDataPath>\r\n",
            "\t<MarkRequiredComplete>true</MarkRequiredComplete>\r\n",
            "\t<CellHyperlinkRepresentation>Show</CellHyperlinkRepresentation>\r\n",
            "</InputField>"
        );
        let mut edits = XmlEdits::new(xml)?;
        add_simple(&mut edits, 0, "AutoEditMode", "true")?;
        assert_eq!(
            edits.finish_with_order(slots::child_order)?,
            xml.replace(
                "\t<CellHyperlinkRepresentation>",
                "\t<AutoEditMode>true</AutoEditMode>\r\n\t<CellHyperlinkRepresentation>"
            )
        );
        Ok(())
    }

    #[test]
    fn isolated_scalar_domains_reject_unknown_wire_codes() {
        for (tag, name) in [
            ("Table", "RowActionsShowType"),
            ("Button", "PictureLocation"),
            ("InputField", "TimeChoiceMode"),
        ] {
            assert!(slots::scalar_xml(tag, name, "999").is_err());
        }
    }

    #[test]
    fn malformed_slots_report_the_form_owner_and_property() {
        for (tag, property, item) in [
            (
                "Button",
                "BackPicture",
                FormItemFactsV8_5_1 {
                    revision: "34".into(),
                    ..Default::default()
                },
            ),
            (
                "InputField",
                "MultipleValuesPicture",
                FormItemFactsV8_5_1 {
                    bag_revision: Some("38".into()),
                    bag_tail: vec![
                        Node::Leaf("{1,0}".into()),
                        Node::Leaf(ibcmd_format_schema::form::EMPTY_PICTURE_BRACE.into()),
                        Node::Leaf("{1,0}".into()),
                    ],
                    ..Default::default()
                },
            ),
        ] {
            let xml = form(&format!("<{tag} name=\"Probe\" id=\"17\"></{tag}>"));
            let facts = FormFactsV8_5_1 {
                items: BTreeMap::from([("17".into(), item)]),
                ..Default::default()
            };
            let Err(error) = apply_form_facts_8_5_1(xml, &facts, &BTreeMap::new(), None, false)
            else {
                panic!("Form <{tag}> accepted missing {property}");
            };
            let message = format!("{error:#}");
            for part in ["Form", tag, "Probe", "17", property] {
                assert!(message.contains(part), "{message}");
            }
        }
    }

    #[test]
    fn picture_color_without_text_color_is_refused_in_221() {
        for (tag, revision) in [("PictureField", "12"), ("PictureDecoration", "6")] {
            let xml = form(&format!(
                "\t\t<{tag} name=\"Icon\" id=\"1\">\r\n\t\t</{tag}>\r\n"
            ));
            let mut facts = FormFactsV8_5_1::default();
            facts.items.insert(
                "1".into(),
                FormItemFactsV8_5_1 {
                    bag_revision: Some(revision.into()),
                    bag_tail: vec![
                        Node::Leaf("0".into()),
                        ibcmd_form_body::layout_8_5_1::parse_node("{3,0,{255}}").unwrap(),
                    ],
                    ..Default::default()
                },
            );
            let render = |writes| {
                apply_form_facts_for_dialect(
                    xml.clone(),
                    &facts,
                    &BTreeMap::new(),
                    None,
                    false,
                    writes,
                )
            };
            let Err(error) = render(true) else {
                panic!("accepted a standalone PictureColor on {tag}");
            };
            assert!(error.to_string().contains("PictureColor without TextColor"));
            assert!(!render(false).unwrap().0.contains("PictureColor"));
        }
    }

    #[test]
    fn picture_facts_follow_the_target_dialect() {
        for tag in ["PictureField", "PictureDecoration"] {
            let xml = form(&format!(
                "\t\t<{tag} name=\"Icon\" id=\"1\">\r\n\t\t\t<TextColor>#112233</TextColor>\r\n\t\t</{tag}>\r\n"
            ));
            let mut facts = FormFactsV8_5_1::default();
            facts
                .items
                .insert("1".into(), FormItemFactsV8_5_1::default());
            for writes in [false, true] {
                let (out, _) = apply_form_facts_for_dialect(
                    xml.clone(),
                    &facts,
                    &BTreeMap::new(),
                    None,
                    false,
                    writes,
                )
                .unwrap();
                assert!(out.contains("<TextColor>#112233</TextColor>"));
                assert_eq!(out.contains("<PictureColor>#112233</PictureColor>"), writes);
            }
        }
    }

    #[test]
    fn a_user_settings_table_without_a_stored_mode_shows_complex_settings() {
        let table = |path: &str| {
            format!(
                "<Form>\r\n\t<Table name=\"Т\" id=\"1\">\r\n\t\t<DataPath>{path}</DataPath>\r\n\t</Table>\r\n</Form>"
            )
        };
        let facts = FormItemFactsV8_5_1 {
            record: vec![Node::Leaf("0".to_owned()); 60],
            ..FormItemFactsV8_5_1::default()
        };
        let written = |xml: &str| {
            let mut edits = XmlEdits::new(xml).unwrap();
            let element = edits
                .elements
                .iter()
                .position(|element| element.tag == "Table")
                .unwrap();
            apply_complex_settings_view_mode(&mut edits, element, &facts).unwrap();
            finish_xml_2_21_edits(edits).unwrap()
        };
        assert!(
            written(&table("КомпоновщикНастроек.UserSettings"))
                .contains("<ComplexSettingsViewMode>Show</ComplexSettingsViewMode>")
        );
        let other = table("Список");
        assert_eq!(written(&other), other);
    }

    /// The appended importance member of a button says `Main` exactly for its
    /// default button (88 of 88 on the БСП 8.5 extension ServiceDesk); the 8.3.27
    /// slot that also says so is set on six of the eight default buttons.
    #[test]
    fn a_main_button_is_the_default_button() {
        let xml = form(
            &[
                button("Create", 20, ""),
                button("Other", 21, ""),
                button("Help", 22, ""),
                // The 8.3.27 slot already said so: written once, not twice.
                button("Known", 23, "\t\t\t<DefaultButton>true</DefaultButton>\r\n"),
            ]
            .concat(),
        );
        let facts = FormFactsV8_5_1 {
            items: BTreeMap::from([
                ("20".to_owned(), button_facts("0")),
                ("21".to_owned(), button_facts("1")),
                ("22".to_owned(), button_facts("2")),
                ("23".to_owned(), button_facts("0")),
            ]),
            ..FormFactsV8_5_1::default()
        };
        // The spelling of the oldest 8.5 build.
        let (written, assets) =
            apply_form_facts_8_5_1(xml, &facts, &BTreeMap::new(), None, false).unwrap();
        assert!(assets.is_empty());
        let expected = form(
            &[
                button(
                    "Create",
                    20,
                    "\t\t\t<DefaultButton>true</DefaultButton>\r\n",
                )
                .replace(
                    "\t\t</Button>",
                    "\t\t\t<ButtonImportance>Main</ButtonImportance>\r\n\t\t</Button>",
                ),
                button("Other", 21, ""),
                button("Help", 22, "").replace(
                    "\t\t</Button>",
                    "\t\t\t<ButtonImportance>Supplementary</ButtonImportance>\r\n\t\t</Button>",
                ),
                button("Known", 23, "\t\t\t<DefaultButton>true</DefaultButton>\r\n").replace(
                    "\t\t</Button>",
                    "\t\t\t<ButtonImportance>Main</ButtonImportance>\r\n\t\t</Button>",
                ),
            ]
            .concat(),
        );
        assert_eq!(written, expected);
    }

    /// A default button whose record holds code `1` (no importance of its
    /// own): the builds that declare it write `Main` there, the others
    /// nothing; the writer spells what its caller says the build does.
    #[test]
    fn a_default_button_of_no_importance_is_main_only_where_the_build_writes_it() {
        let xml = form(&button(
            "Default",
            30,
            "\t\t\t<DefaultButton>true</DefaultButton>\r\n",
        ));
        let facts = FormFactsV8_5_1 {
            items: BTreeMap::from([("30".to_owned(), button_facts("1"))]),
            ..FormFactsV8_5_1::default()
        };
        let written = |writes: bool| {
            let (written, assets) =
                apply_form_facts_8_5_1(xml.clone(), &facts, &BTreeMap::new(), None, writes)
                    .unwrap();
            assert!(assets.is_empty());
            written
        };
        assert_eq!(written(false), xml);
        assert_eq!(
            written(true),
            xml.replace(
                "\t\t</Button>",
                "\t\t\t<ButtonImportance>Main</ButtonImportance>\r\n\t\t</Button>",
            )
        );
    }

    #[test]
    fn a_stored_8_5_button_omits_only_its_automatic_background() {
        let facts = FormFactsV8_5_1 {
            items: BTreeMap::from([("30".to_owned(), button_facts("0"))]),
            ..FormFactsV8_5_1::default()
        };
        for color in ["auto", "#010203"] {
            let background = format!("\t\t\t<BackColor>{color}</BackColor>\r\n");
            let xml = form(&button("Default", 30, &background));
            let (written, _) =
                apply_form_facts_8_5_1(xml, &facts, &BTreeMap::new(), None, true).unwrap();
            assert_eq!(written.contains("<BackColor>"), color != "auto");
            assert_eq!(written.contains(&background), color != "auto");
            assert!(written.contains("<ButtonImportance>Main</ButtonImportance>"));
        }
    }

    #[test]
    fn adopted_form_group_event_keeps_call_type_after_8_5_facts() {
        use ibcmd_form_body::adoption_without_base_form;
        let event_id = "a3da1388-983a-4d28-87f2-5096d7e3a4ef";
        let block = format!("{{1,{event_id},\"ClickHandler\",1,0,{event_id},0,1}}");
        let adoption = adoption_without_base_form(&block).unwrap();
        let mut tail = vec![Node::Leaf("0".to_owned()); 13];
        tail[3] = Node::Leaf(ibcmd_format_schema::form::EMPTY_PICTURE_BRACE.to_owned());
        tail[4] = ibcmd_form_body::layout_8_5_1::parse_node(&block).unwrap();
        let mut facts = FormFactsV8_5_1::default();
        facts.items.insert(
            "1".to_owned(),
            FormItemFactsV8_5_1 {
                revision: "22".to_owned(),
                kind: Some("5".to_owned()),
                bag_revision: Some("38".to_owned()),
                bag: vec![Node::Leaf("0".to_owned()); 42],
                bag_tail: tail,
                ..FormItemFactsV8_5_1::default()
            },
        );
        let xml = form("\t\t<UsualGroup name=\"Clickable\" id=\"1\">\r\n\t\t</UsualGroup>\r\n");
        let (written, _) =
            apply_form_facts_8_5_1(xml, &facts, &BTreeMap::new(), Some(&adoption), false).unwrap();
        assert!(
            written.contains("<Event name=\"Click\" callType=\"Before\">ClickHandler</Event>"),
            "{written}"
        );
    }
    #[test]
    fn group_handler_tokens_with_unmodeled_suffixes_are_refused() {
        let id = "a3da1388-983a-4d28-87f2-5096d7e3a4ef";
        for block in [
            format!("{{1,{id},\"ClickHandler\"UNMODELED,1,0,{id},0,1}}"),
            format!("{{1,{id},\"\",1,0,{id},0,2,\"AfterHandler\"UNMODELED,1}}"),
        ] {
            let node = ibcmd_form_body::layout_8_5_1::parse_node(&block).unwrap();
            let xml = form("\t\t<UsualGroup name=\"Clickable\" id=\"1\">\r\n\t\t</UsualGroup>\r\n");
            let mut edits = XmlEdits::new(&xml).unwrap();
            let group = edits
                .elements
                .iter()
                .position(|item| item.tag == "UsualGroup")
                .unwrap();
            assert!(
                apply_group_events(&mut edits, group, &node, None).is_err(),
                "{block}"
            );
        }
    }

    #[test]
    fn hierarchy_panel_location_preserves_known_codes_and_refuses_unknown_shapes() {
        let xml = |property: &str| {
            format!("<Form>\r\n\t<Table name=\"Rows\" id=\"1\">\r\n{property}\t</Table>\r\n</Form>")
        };
        let item = |code: Node| {
            let mut tail = [
                "2", "2", "0", "0", "\"\"", "\"\"", "0", "1", "0", "0", "2", "0", "2", "1", "0",
                "2", "0", "2", "1", "0", "0", "0", "0", "0", "1", "0", "1", "0",
            ]
            .into_iter()
            .map(|value| Node::Leaf(value.to_owned()))
            .collect::<Vec<_>>();
            tail[2] = code;
            FormItemFactsV8_5_1 {
                revision: "73".to_owned(),
                tail,
                ..FormItemFactsV8_5_1::default()
            }
        };
        let write = |item| {
            let facts = FormFactsV8_5_1 {
                items: BTreeMap::from([("1".to_owned(), item)]),
                ..FormFactsV8_5_1::default()
            };
            apply_form_facts_8_5_1(xml(""), &facts, &BTreeMap::new(), None, false)
        };
        for (code, property) in [
            ("0", ""),
            (
                "1",
                "\t\t<HierarchyPanelLocation>None</HierarchyPanelLocation>\r\n",
            ),
        ] {
            let (actual, assets) = write(item(Node::Leaf(code.to_owned()))).unwrap();
            assert_eq!(actual, xml(property));
            assert!(assets.is_empty());
        }
        for code in [
            Node::Leaf("2".to_owned()),
            Node::Leaf("999".to_owned()),
            Node::List(Vec::new()),
        ] {
            assert!(write(item(code)).is_err());
        }
        for length in [0, 27, 29] {
            let mut malformed = item(Node::Leaf("1".to_owned()));
            malformed.tail.resize(length, Node::Leaf("0".to_owned()));
            assert!(write(malformed).is_err());
        }
    }

    #[test]
    fn child_items_title_location_preserves_codes_order_and_refuses_unknown_shapes() {
        let xml = |property: &str| {
            format!(
                "<Form>\r\n\t<ChildItemsWidth>Equal</ChildItemsWidth>\r\n\t<HorizontalAlign>Left</HorizontalAlign>\r\n\t<VerticalAlign>Top</VerticalAlign>\r\n{property}\t<AutoFillCheck>false</AutoFillCheck>\r\n\t<AutoCommandBar name=\"ФормаКоманднаяПанель\" id=\"-1\"/>\r\n</Form>"
            )
        };
        let root_tail = |code: Node| {
            let mut tail = [
                "{1,0}",
                "{4,0,{0},\"\",-1,-1,1,0,\"\"}",
                "0",
                "0",
                "3",
                "0",
                "2",
                "4",
                "0",
                "0",
                "2",
                "0",
            ]
            .into_iter()
            .map(|value| Node::Leaf(value.to_owned()))
            .collect::<Vec<_>>();
            tail[8] = code;
            tail
        };
        let write = |tail: Vec<Node>| {
            let facts = FormFactsV8_5_1 {
                root_tail: tail,
                ..FormFactsV8_5_1::default()
            };
            apply_form_facts_8_5_1(xml(""), &facts, &BTreeMap::new(), None, false)
        };
        for (code, property) in [
            ("0", ""),
            (
                "1",
                "\t<ChildItemsTitleLocation>Left</ChildItemsTitleLocation>\r\n",
            ),
            (
                "2",
                "\t<ChildItemsTitleLocation>LeftIfPossible</ChildItemsTitleLocation>\r\n",
            ),
            (
                "3",
                "\t<ChildItemsTitleLocation>Top</ChildItemsTitleLocation>\r\n",
            ),
        ] {
            let (actual, assets) = write(root_tail(Node::Leaf(code.to_owned()))).unwrap();
            assert_eq!(actual, xml(property), "code={code}");
            assert!(assets.is_empty());
        }
        for code in [
            Node::Leaf("4".to_owned()),
            Node::Leaf("999".to_owned()),
            Node::List(Vec::new()),
        ] {
            assert!(write(root_tail(code)).is_err());
        }
        for length in [1, 11, 13] {
            let mut malformed = root_tail(Node::Leaf("3".to_owned()));
            malformed.resize(length, Node::Leaf("0".to_owned()));
            assert!(write(malformed).is_err(), "length={length}");
        }
    }

    #[test]
    fn table_mark_required_complete_preserves_codes_order_and_refuses_unknown_shapes() {
        let xml = |property: &str| {
            format!(
                "<Form>\r\n\t<Table name=\"Rows\" id=\"1\">\r\n\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n{property}\t\t<SearchOnInput>Use</SearchOnInput>\r\n\t</Table>\r\n</Form>"
            )
        };
        let item = |code: Node| {
            let mut tail = [
                "2", "2", "0", "0", "\"\"", "\"\"", "0", "1", "0", "0", "2", "0", "2", "1", "0",
                "2", "0", "2", "1", "0", "0", "0", "0", "0", "1", "0", "1", "0",
            ]
            .into_iter()
            .map(|value| Node::Leaf(value.to_owned()))
            .collect::<Vec<_>>();
            tail[15] = code;
            FormItemFactsV8_5_1 {
                revision: "73".to_owned(),
                tail,
                ..FormItemFactsV8_5_1::default()
            }
        };
        let write = |item| {
            let facts = FormFactsV8_5_1 {
                items: BTreeMap::from([("1".to_owned(), item)]),
                ..FormFactsV8_5_1::default()
            };
            apply_form_facts_8_5_1(xml(""), &facts, &BTreeMap::new(), None, false)
        };
        for (code, property) in [
            (
                "0",
                "\t\t<MarkRequiredComplete>false</MarkRequiredComplete>\r\n",
            ),
            (
                "1",
                "\t\t<MarkRequiredComplete>true</MarkRequiredComplete>\r\n",
            ),
            ("2", ""),
        ] {
            let (actual, assets) = write(item(Node::Leaf(code.to_owned()))).unwrap();
            assert_eq!(actual, xml(property), "code={code}");
            assert!(assets.is_empty());
        }
        for code in [
            Node::Leaf("3".to_owned()),
            Node::Leaf("999".to_owned()),
            Node::List(Vec::new()),
        ] {
            assert!(write(item(code)).is_err());
        }
        for length in [0, 27, 29] {
            let mut malformed = item(Node::Leaf("0".to_owned()));
            malformed.tail.resize(length, Node::Leaf("0".to_owned()));
            assert!(write(malformed).is_err(), "length={length}");
        }
    }

    #[test]
    fn upgrade_table_does_not_synthesize_mark_required_complete_from_auto_mark_incomplete() {
        let input = concat!(
            "<Form>\r\n",
            "\t<ChildItems>\r\n",
            "\t\t<Table name=\"Rows\" id=\"1\">\r\n",
            "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n",
            "\t\t\t<DataPath>Rows</DataPath>\r\n",
            "\t\t</Table>\r\n",
            "\t\t<InputField name=\"Field\" id=\"2\">\r\n",
            "\t\t\t<DataPath>Field</DataPath>\r\n",
            "\t\t\t<AutoMarkIncomplete>true</AutoMarkIncomplete>\r\n",
            "\t\t</InputField>\r\n",
            "\t</ChildItems>\r\n",
            "</Form>"
        );
        let upgraded = apply_xml_2_21_upgrade_defaults(input.to_owned()).unwrap();
        let table_start = upgraded.find("<Table").unwrap();
        let table_end = upgraded.find("</Table>").unwrap();
        assert!(
            !upgraded[table_start..table_end].contains("MarkRequiredComplete"),
            "{upgraded}"
        );
        let input_start = upgraded.find("<InputField").unwrap();
        let input_end = upgraded.find("</InputField>").unwrap();
        assert!(
            upgraded[input_start..input_end]
                .contains("<MarkRequiredComplete>true</MarkRequiredComplete>"),
            "{upgraded}"
        );
    }
}
