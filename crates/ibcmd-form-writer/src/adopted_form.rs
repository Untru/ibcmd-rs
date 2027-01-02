//! An extension's adopted form compiled from its `Form.xml`: the form
//! without `<BaseForm>` and `callType` through the native form writer, its
//! event blocks with the interceptors' call types, and the base form after it
//! -- compiled from `<BaseForm>` too, or put back from the base row.
//!
//! It moved from the root's `src/mssql/offline_compile.rs`, whose staging
//! code reads the root's loader, metadata model and exporter; this part reads
//! only the form writer's entry points and crates. The root reaches it as
//! `mssql::offline_compile::adopted_form`.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::{Context, Result, bail};

use ibcmd_form_native::FormCommandActionCallType;
use ibcmd_form_schema::embedded_spreadsheet::FORM_NAMESPACE;
use ibcmd_form_schema::{
    FORM_EVENT_CALL_TYPE_ATTRIBUTE, FORM_EVENT_ELEMENT, FormCommandSchema, FormHandlerSlots,
};
use ibcmd_metadata_source::MetadataSource;
use ibcmd_xml::{AttributeKind, XmlElement, XmlNode};

const STANDALONE_COMMAND_ACTION_PATH: [&[u8]; 4] = [
    b"Form",
    b"Commands",
    b"Command",
    FormCommandSchema::ACTION_XML_NAME.as_bytes(),
];

fn form_elements<'a>(
    root: &'a XmlElement,
    tag: &'static str,
) -> impl Iterator<Item = &'a XmlElement> {
    let mut pending = vec![root];
    std::iter::from_fn(move || {
        let node = pending.pop()?;
        pending.extend(node.children().iter().filter_map(|child| match child {
            XmlNode::Element(element) => Some(element),
            _ => None,
        }));
        Some(node)
    })
    .filter(move |node| node.name().local() == tag)
}

fn has_event_interceptors(root: &XmlElement) -> bool {
    form_elements(root, FORM_EVENT_ELEMENT).any(|node| {
        node.attributes().iter().any(|attribute| {
            matches!(attribute.kind(), AttributeKind::Ordinary(name)
                if name.local() == FORM_EVENT_CALL_TYPE_ATTRIBUTE)
        })
    })
}

/// The template stores event names and handlers with a fixed Before code.
pub(super) fn parse_template_form(xml: &[u8]) -> Result<crate::FormXmlBodyProperties> {
    parse_template_form_for(xml, crate::FormReadMode::PreserveExplicit)
}

pub(super) fn parse_template_form_for(
    xml: &[u8],
    mode: crate::FormReadMode,
) -> Result<crate::FormXmlBodyProperties> {
    let document = ibcmd_xml::XmlReader::from_slice(xml)?;
    for block in form_elements(document.root(), "Events") {
        let mut names = BTreeSet::new();
        for event in form_elements(block, FORM_EVENT_ELEMENT) {
            // The writable model drops blank handlers. They neither occupy
            // a slot nor compete with a live handler of the same name.
            if event.children().iter().all(|child| match child {
                XmlNode::Text(text) => text.value().trim().is_empty(),
                XmlNode::CData(text) => text.value().trim().is_empty(),
                _ => false,
            }) {
                continue;
            }
            for attribute in event.attributes() {
                let AttributeKind::Ordinary(key) = attribute.kind() else {
                    continue;
                };
                if key.local() == FORM_EVENT_CALL_TYPE_ATTRIBUTE
                    && (key.raw() != FORM_EVENT_CALL_TYPE_ATTRIBUTE
                        || attribute.value() != "Before")
                {
                    bail!("the form template cannot store this event interceptor");
                }
                if key.raw() == "name" && !names.insert(attribute.value()) {
                    // Several events share one UUID, so a repeated UUID may
                    // still spell different ones.
                    anyhow::ensure!(
                        uuid::Uuid::parse_str(attribute.value()).is_ok(),
                        "the form template cannot store a repeated event"
                    );
                }
            }
        }
    }
    let properties = crate::parse_form_properties(xml, mode)?;
    if crate::form::load_8_5_1::is_xml_2_22_form(xml)
        && !document.root().children().iter().any(
            |node| matches!(node, XmlNode::Element(child) if child.name().local() == "BaseForm"),
        )
        && properties
            .commands
            .iter()
            .flat_map(|command| &command.actions)
            .any(|(mode, _)| *mode == Some(FormCommandActionCallType::ChangeAndValidate))
    {
        bail!(
            "the form template cannot establish adoption for a 2.22 ChangeAndValidate command without BaseForm"
        );
    }
    Ok(properties)
}

/// Split a direct BaseForm into a complete Form document of its own. Byte
/// spans keep every inherited namespace and source string intact; the base's
/// controls must never enter the ordinary parser for the extension's root.
pub fn split_form_base_xml(xml: &str) -> Result<Option<(String, String)>> {
    use quick_xml::events::Event;
    // The slice reader consumes UTF-8 BOM without adding it to its byte
    // cursor. Normalize the input used for spans, then preserve own's BOM.
    let had_bom = xml.starts_with('\u{feff}');
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let document = ibcmd_xml::XmlReader::from_slice(xml.as_bytes())
        .context("adopted Form.xml is malformed")?;
    if document.root().name().local() != "Form" {
        // without_adoption also folds standalone Events fragments. They have
        // no enclosing Form/BaseForm pair; full body validation stays with
        // the native form writer.
        return Ok(None);
    }
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut depth = 0usize;
    let mut root_open = None::<String>;
    let mut root_name = None::<String>;
    let mut root_version = None::<String>;
    let mut open_base = None::<(usize, usize)>;
    let mut base_span = None::<(usize, usize, usize, usize)>;
    loop {
        let start = usize::try_from(reader.buffer_position())?;
        let event = reader.read_event()?;
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(node) | Event::Empty(node) => {
                let end = usize::try_from(reader.buffer_position())?;
                let name = node.local_name();
                let version = node
                    .attributes()
                    .filter_map(|a| a.ok())
                    .find(|a| a.key.local_name().as_ref() == b"version")
                    .map(|a| {
                        a.decode_and_unescape_value(reader.decoder())
                            .map(|v| v.into_owned())
                    })
                    .transpose()?;
                if depth == 0 {
                    root_open = Some(xml[start..end].to_owned());
                    root_name = Some(std::str::from_utf8(node.name().as_ref())?.to_owned());
                    root_version = version;
                } else if name.as_ref() == b"BaseForm" {
                    if depth != 1 || open_base.is_some() || base_span.is_some() {
                        bail!("BaseForm must occur once as a direct Form child");
                    }
                    if let (Some(base), Some(root)) = (version.as_deref(), root_version.as_deref())
                        && base != root
                    {
                        bail!("BaseForm dialect {base} differs from Form dialect {root}");
                    }
                    if empty {
                        base_span = Some((start, end, end, end));
                    } else {
                        open_base = Some((start, end));
                    }
                }
                if !empty {
                    depth += 1;
                }
            }
            Event::End(node) => {
                if node.local_name().as_ref() == b"BaseForm" {
                    let (base_start, inner_start) =
                        open_base.take().context("BaseForm end without start")?;
                    base_span = Some((
                        base_start,
                        usize::try_from(reader.buffer_position())?,
                        inner_start,
                        start,
                    ));
                }
                depth = depth.checked_sub(1).context("Form XML depth underflow")?;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let Some((start, end, inner_start, inner_end)) = base_span else {
        return Ok(None);
    };
    let root_open = root_open.context("Form opening tag is missing")?;
    let root_name = root_name.context("Form root name is missing")?;
    let base = format!("{root_open}{}</{root_name}>", &xml[inner_start..inner_end]);
    let mut own = xml.to_owned();
    own.replace_range(start..end, "");
    if had_bom {
        own.insert(0, '\u{feff}');
    }
    Ok(Some((own, base)))
}

/// Compile an adopted form entirely from source XML, including its
/// inherited base when it has one.
/// The base is a distinct stored form body, not a second batch of root items.
/// A base has no source module here; the extension's BSL belongs only to own.
pub fn compile_adopted_form_body_base_free(
    form_xml: &[u8],
    module_text: Option<&[u8]>,
    source: Option<&dyn MetadataSource>,
    items_root: Option<&Path>,
) -> Result<Option<String>> {
    compile_adopted_form_body_with_inherited(
        form_xml,
        module_text,
        source,
        items_root,
        None,
        false,
        false,
    )
}

pub(super) fn compile_adopted_form_body_with_inherited(
    form_xml: &[u8],
    module_text: Option<&[u8]>,
    source: Option<&dyn MetadataSource>,
    items_root: Option<&Path>,
    inherited_form: Option<&crate::FormXmlBodyProperties>,
    anonymous_skeleton_services: bool,
    descriptor_adopted: bool,
) -> Result<Option<String>> {
    let xml = std::str::from_utf8(form_xml).context("Form.xml is not UTF-8")?;
    let split = split_form_base_xml(xml)?;
    if split.is_none() {
        let document = ibcmd_xml::XmlReader::from_slice(form_xml)?;
        if inherited_form.is_none() && !has_event_interceptors(document.root()) {
            return Ok(None);
        }
    }
    let (own_xml, call_types) = without_adoption(xml)?;
    let anonymous_skeleton_services = anonymous_skeleton_services && split.is_none();
    let adopted = split.is_some() || descriptor_adopted;
    let compile = |xml: &str, module| {
        let mut defaults = crate::RootPatchDefaults::for_adopted_form()
            .with_command_slots(xml.as_bytes(), adopted);
        if inherited_form.is_some() && !crate::writes_8_5_layout(xml.as_bytes()) {
            defaults.anonymous_skeleton_services = anonymous_skeleton_services;
            crate::compile_native_form_body_8_3_inner(
                xml.as_bytes(),
                module,
                source,
                items_root,
                inherited_form,
                defaults,
            )
        } else {
            crate::compile_native_form_body_ordinary_with_defaults(
                xml.as_bytes(),
                module,
                source,
                items_root,
                defaults,
            )
        }
    };
    let own = compile(&own_xml, module_text)?;
    let own = with_call_type_blocks(&own, &call_types)?;
    let Some((_, base_xml)) = split else {
        ibcmd_form_body::parse_form_body_plain(&own)
            .context("source-built adopted form does not parse back")?;
        return Ok(Some(own));
    };
    let (base_xml, base_call_types) = fold_form_handlers(&base_xml, true)?;
    let base = with_call_type_blocks(&compile(&base_xml, None)?, &base_call_types)?;
    let trimmed = own.trim_end();
    let head = trimmed
        .strip_suffix(",0,0}")
        .context("compiled adopted form has no ordinary ending")?;
    let base = base.trim().trim_start_matches('\u{feff}');
    let result = format!("{head},1,{base},0}}{}", &own[trimmed.len()..]);
    ibcmd_form_body::parse_form_body_plain(&result)
        .context("source-built adopted form does not parse back")?;
    Ok(Some(result))
}

/// The body of a form an extension adopts, compiled from its `Form.xml`:
/// the form without `<BaseForm>` and `callType` compiles as a configuration's
/// form, its event blocks then take the call types
/// (the root's `mssql_dump::form_extension`: `Before` code 0, `Override` 2,
/// `After` an empty first handler and the handler second, code 1), and the
/// base form body the base row carries is put back after it
/// (`...,1,<base form body>,0` where a form body ends `...,0,0`). An edit of
/// `<BaseForm>` itself is not taken; the load's own check refuses it.
pub fn adopted_form_body(
    form_xml: &[u8],
    module_text: Option<&[u8]>,
    source: Option<&dyn MetadataSource>,
    items_root: Option<&Path>,
    base_body: &[u8],
) -> Result<Vec<u8>> {
    let xml = String::from_utf8(form_xml.to_vec()).context("Form.xml is not UTF-8")?;
    // A patch reuses the stored snapshot. Check the supplied properties
    // before removing the snapshot from the XML sent to the writer.
    let snapshot = if crate::writes_8_5_layout(form_xml) {
        split_form_base_xml(&xml)?.map(|(_, base)| base)
    } else {
        None
    };
    let snapshot = snapshot
        .as_deref()
        .map(ibcmd_xml::XmlEdits::new)
        .transpose()?;
    if crate::form::load_8_5_1::is_xml_2_22_form(form_xml)
        && let Some(base) = &snapshot
    {
        crate::form::load_8_5_1::validate_2_22_properties(base)?;
    }
    let (own, call_types) = without_adoption(&xml)?;
    let compile = |xml: &str| -> Result<String> {
        let packed =
            crate::pack_native_adopted_part_blob(xml.as_bytes(), module_text, source, items_root)?;
        String::from_utf8(ibcmd_module_blob::inflate_raw(&packed.blob)?)
            .context("the compiled form body is not UTF-8")
    };
    let plain = compile(&own)?;
    let plain = with_call_type_blocks(&plain, &call_types)?;
    let base_plain = String::from_utf8(ibcmd_module_blob::inflate_raw(base_body)?)
        .context("the base form body is not UTF-8")?;
    let parsed = ibcmd_form_body::parse_form_body_plain(&base_plain)?;
    if parsed
        .trailing
        .get(5)
        .is_some_and(|field| field.trim() == "0")
        && parsed
            .trailing
            .get(6)
            .is_some_and(|field| field.trim() == "0")
    {
        if xml.contains("<BaseForm") {
            bail!("Form.xml adds a BaseForm the stored form does not have");
        }
        // Common forms adopted without a base record keep the ordinary body
        // ending; only their event blocks acquire interceptor codes.
        return ibcmd_module_blob::deflate_raw(plain.as_bytes());
    }
    let mut base_form = match (
        parsed.trailing.get(5).map(|f| f.trim()),
        parsed.trailing.get(6),
    ) {
        (Some("1"), Some(base)) if base.trim().starts_with('{') => base.trim().to_owned(),
        _ => bail!("the base form body is not an adopted form's"),
    };
    if let Some(base) = snapshot {
        crate::form::load_8_5_1::materialize_snapshot_bars(&base, &mut base_form)?;
    }
    let trimmed = plain.trim_end();
    let Some(head) = trimmed.strip_suffix(",0,0}") else {
        bail!("the compiled form body does not end as a form body does");
    };
    let spliced = format!("{head},1,{base_form},0}}{}", &plain[trimmed.len()..]);
    ibcmd_module_blob::deflate_raw(spliced.as_bytes())
}

/// The stand-in handler an adopted form's event compiles under: one per
/// stored event, its bindings kept aside.
pub const STAND_IN: &str = "ИбкмдПерехватчик";

/// The `(handler, call type)` bindings of one stored event, as the form's
/// `<Event>` lines spell them (the root's `mssql_dump::form_extension`).
type Bindings = Vec<(String, String)>;

/// The form XML without `<BaseForm>`, each event's interceptor lines folded
/// into one line under a stand-in handler, and the stand-ins' bindings.
pub fn without_adoption(
    xml: &str,
) -> Result<(String, std::collections::BTreeMap<String, Bindings>)> {
    fold_form_handlers(xml, false)
}

fn fold_form_handlers(
    xml: &str,
    snapshot: bool,
) -> Result<(String, std::collections::BTreeMap<String, Bindings>)> {
    let document = ibcmd_xml::XmlReader::from_slice(xml.as_bytes())
        .context("adopted Form.xml is malformed")?;
    let handlers: BTreeSet<_> = form_elements(document.root(), FORM_EVENT_ELEMENT)
        .map(|node| {
            let handler: String = node
                .children()
                .iter()
                .filter_map(|child| match child {
                    XmlNode::Text(text) => Some(text.value()),
                    XmlNode::CData(text) => Some(text.value()),
                    _ => None,
                })
                .collect();
            handler.trim().to_owned()
        })
        .collect();
    let split = split_form_base_xml(xml)?;
    let standalone = !snapshot && split.is_none();
    let supported = crate::form::load_8_5_1::has_supported_form_version(xml.as_bytes());
    let mut reader = quick_xml::NsReader::from_str(xml);
    let mut depth = 0usize;
    let mut matched_path_depth = 0usize;
    let mut standalone_interceptor = false;
    loop {
        use quick_xml::events::Event;
        let event = reader.read_event()?;
        if standalone_interceptor && !matches!(&event, Event::Text(_) | Event::End(_)) {
            bail!("a command action interceptor requires a plain-text handler");
        }
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(node) | Event::Empty(node) => {
                let matches_action_path = matched_path_depth == depth
                    && STANDALONE_COMMAND_ACTION_PATH.get(depth) == Some(&node.name().as_ref())
                    && matches!(reader.resolve_element(node.name()).0,
                        quick_xml::name::ResolveResult::Bound(namespace)
                            if namespace.as_ref() == FORM_NAMESPACE.as_bytes());
                for attribute in node.attributes() {
                    let attribute = attribute?;
                    if attribute.key.local_name().as_ref() != b"callType" {
                        continue;
                    }
                    if attribute.key.as_ref() != b"callType" {
                        bail!("namespaced callType attributes are unsupported");
                    }
                    let call_type = attribute.decode_and_unescape_value(reader.decoder())?;
                    let node_name = node.name().local_name();
                    let change_and_validate = call_type == "ChangeAndValidate"
                        && matches!(node_name.as_ref(), b"Event" | b"Action");
                    if !matches!(call_type.as_ref(), "Before" | "After" | "Override")
                        && !change_and_validate
                    {
                        bail!("unsupported form interceptor callType {call_type:?}");
                    }
                    if standalone
                        && node_name.as_ref() == FormCommandSchema::ACTION_XML_NAME.as_bytes()
                        && FormCommandActionCallType::from_xml(&call_type)
                            != Some(FormCommandActionCallType::Before)
                    {
                        // Standalone interceptors require plain text or an empty action.
                        if !supported
                            || !matches_action_path
                            || depth + 1 != STANDALONE_COMMAND_ACTION_PATH.len()
                            || node.attributes().count() != 1
                        {
                            bail!("unsupported command action interceptor {call_type:?}");
                        }
                        standalone_interceptor = !empty;
                    }
                }
                if !empty {
                    depth += 1;
                    if matches_action_path {
                        matched_path_depth = depth;
                    }
                }
            }
            Event::End(_) => {
                standalone_interceptor = false;
                depth = depth.checked_sub(1).context("Form XML depth underflow")?;
                matched_path_depth = matched_path_depth.min(depth);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let own = split.map_or_else(|| xml.to_owned(), |(own, _)| own);
    let mut stand_ins = std::collections::BTreeMap::new();
    let mut next_handler = 0;
    let mut allocate_handler = || loop {
        let candidate = format!("{STAND_IN}{next_handler}");
        next_handler += 1;
        if !handlers.contains(&candidate) {
            break candidate;
        }
    };
    let mut out = String::with_capacity(own.len());
    // Use XML spans so comments and CDATA never allocate a stand-in.
    let text = own.trim_start_matches('\u{feff}');
    let mut reader = quick_xml::Reader::from_str(text);
    let mut copied = 0;
    out.push_str(&own[..own.len() - text.len()]);
    loop {
        use quick_xml::events::Event;
        match reader.read_event()? {
            Event::Start(node) if node.as_ref() == b"Events" => {
                let body = reader.read_to_end(node.name())?;
                let start = usize::try_from(body.start)?;
                out.push_str(&text[copied..start]);
                copied = usize::try_from(body.end)?;
                out.push_str(&folded_events(
                    &text[start..copied],
                    &mut stand_ins,
                    &mut allocate_handler,
                )?);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    out.push_str(&text[copied..]);
    // A differently spelled/prefixed Events container must not bypass the
    // folding pass and silently compile an interceptor as Before.
    let rewritten = ibcmd_xml::XmlReader::from_slice(out.as_bytes())?;
    if has_event_interceptors(rewritten.root()) {
        bail!("unsupported Events XML spelling leaves an uncompiled interceptor");
    }
    Ok((out, stand_ins))
}

/// Fold each event name into one line under a distinct stand-in.
fn folded_events(
    body: &str,
    stand_ins: &mut std::collections::BTreeMap<String, Bindings>,
    allocate_handler: &mut impl FnMut() -> String,
) -> Result<String> {
    let mut order = Vec::new();
    let mut groups = std::collections::BTreeMap::<String, Bindings>::new();
    let mut reader = quick_xml::Reader::from_str(body);
    let mut first_start = None;
    let mut last_end = 0;
    loop {
        let start = usize::try_from(reader.buffer_position())?;
        match reader.read_event()? {
            quick_xml::events::Event::Start(node) if node.name().as_ref() == b"Event" => {
                reader.read_to_end(node.name())?;
            }
            quick_xml::events::Event::Empty(node) if node.name().as_ref() == b"Event" => {}
            quick_xml::events::Event::Eof => break,
            quick_xml::events::Event::Comment(_) => continue,
            quick_xml::events::Event::Text(text) if text.xml_content()?.trim().is_empty() => {
                continue;
            }
            _ => bail!("unsupported content in form Events"),
        }
        let end = usize::try_from(reader.buffer_position())?;
        first_start.get_or_insert(start);
        let event_xml = ibcmd_xml::XmlReader::from_slice(&body.as_bytes()[start..end])
            .context("form event XML is malformed")?;
        let node = event_xml.root();
        let attr = |name: &str| {
            node.attributes()
                .iter()
                .find_map(|attribute| match attribute.kind() {
                    ibcmd_xml::AttributeKind::Ordinary(key) if key.raw() == name => {
                        Some(attribute.value())
                    }
                    _ => None,
                })
        };
        let name = attr("name").context("form event has no name")?.to_owned();
        let call_type = attr("callType").map(str::to_owned);
        if node
            .children()
            .iter()
            .any(|child| matches!(child, ibcmd_xml::XmlNode::Element(_)))
        {
            bail!("form event handler must be text");
        }
        let handler = node
            .children()
            .iter()
            .filter_map(|child| match child {
                ibcmd_xml::XmlNode::Text(text) => Some(text.value()),
                ibcmd_xml::XmlNode::CData(text) => Some(text.value()),
                _ => None,
            })
            .collect::<String>();
        if !groups.contains_key(&name) {
            order.push(name.clone());
        }
        groups.entry(name).or_default().push((
            handler.trim().to_owned(),
            call_type.unwrap_or_else(|| "Before".to_owned()),
        ));
        last_end = end;
    }
    let Some(first_start) = first_start else {
        return Ok(body.to_owned());
    };
    let indent_start = body[..first_start].rfind('\n').map_or(0, |at| at + 1);
    let indent = &body[indent_start..first_start];
    let mut folded = Vec::new();
    for name in order {
        let stand_in = allocate_handler();
        stand_ins.insert(
            stand_in.clone(),
            groups.remove(&name).context("missing event bindings")?,
        );
        folded.push(format!("<Event name=\"{name}\">{stand_in}</Event>"));
    }
    Ok(format!(
        "{}{}{}",
        &body[..first_start],
        folded.join(&format!("\r\n{indent}")),
        &body[last_end..]
    ))
}

/// Replace each compiled stand-in with its resolved slots in stored order.
pub fn with_call_type_blocks(
    plain: &str,
    stand_ins: &std::collections::BTreeMap<String, Bindings>,
) -> Result<String> {
    let mut pending: BTreeSet<_> = stand_ins.keys().map(String::as_str).collect();
    let mut out = String::with_capacity(plain.len() + 256);
    let mut copied = 0;
    let mut at = 0;
    while let Some(offset) = plain[at..].find('{') {
        let start = at + offset;
        at = start + 1;
        let Some((fields, end)) = ibcmd_1c_text::brace_list::fields(plain, start) else {
            continue;
        };
        let Ok(count) = fields.first().copied().unwrap_or_default().parse::<usize>() else {
            continue;
        };
        if count == 0 || fields.len() != 3 + 5 * count {
            continue;
        }
        let head = 1 + 2 * count;
        if fields[head] != "1" || fields[head + 1] != "0" {
            continue;
        }
        let events = (0..count)
            .map(|index| (fields[1 + 2 * index], fields[2 + 2 * index]))
            .collect::<Vec<_>>();
        let configuration_style = events.iter().enumerate().all(|(index, (event, _))| {
            let tail = head + 2 + 3 * index;
            fields[tail] == *event && fields[tail + 1] == "0" && fields[tail + 2] == "1"
        });
        if !configuration_style {
            continue;
        }
        if !events
            .iter()
            .any(|(_, name)| stand_ins.contains_key(name.trim_matches('"')))
        {
            continue;
        }
        let mut first = Vec::new();
        let mut tails = Vec::new();
        for (event, quoted) in &events {
            let placeholder = quoted.trim_matches('"');
            let Some(bindings) = stand_ins.get(placeholder) else {
                first.push(format!("{event},{quoted}"));
                tails.push(format!("{event},0,1"));
                continue;
            };
            pending.remove(placeholder);
            let slots = FormHandlerSlots::from_event_actions(bindings.iter().map(
                |(handler, call_type)| {
                    (
                        FormCommandActionCallType::from_xml(call_type),
                        handler.as_str(),
                    )
                },
            ));
            // No handler named: the platform stores no event record at all.
            if slots.is_empty() {
                continue;
            }
            let (primary_code, primary_handler) = match slots.primary() {
                Some((call_type, handler)) => (call_type.primary_code(), *handler),
                None => (FormCommandActionCallType::Before.primary_code(), ""),
            };
            first.push(format!(
                "{event},\"{}\"",
                primary_handler.replace('"', "\"\"")
            ));
            let mut tail = format!("{event},{primary_code},{}", slots.stored_binding_count());
            if let Some(handler) = slots.after() {
                tail.push_str(&format!(",\"{}\",1", handler.replace('"', "\"\"")));
            }
            tails.push(tail);
        }
        out.push_str(&plain[copied..start]);
        if first.is_empty() {
            // Every event of the block named no handler: the native empty
            // collection, as the writer stores a form without events.
            out.push_str("{0,1,0}");
        } else {
            out.push_str(&format!(
                "{{{},{},1,0,{}}}",
                first.len(),
                first.join(","),
                tails.join(",")
            ));
        }
        copied = end;
        at = end;
    }
    anyhow::ensure!(pending.is_empty(), "compiled form omitted an event binding");
    out.push_str(&plain[copied..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn detached_extended_form_stores_named_services_without_native_ids() -> anyhow::Result<()> {
        const HEAD: &str = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20">"#;
        let source = format!(
            r#"{HEAD}<WindowOpeningMode>LockOwnerWindow</WindowOpeningMode><AutoTitle>false</AutoTitle>
            <AutoCommandBar name="FormCommandBar" id="-1"><ChildItems>
                <Button name="Accept" id="41"/><Button name="Save" id="23"/>
            </ChildItems></AutoCommandBar>
            <ChildItems><UsualGroup name="History" id="72"/><InputField name="Organization" id="32"/>
                <Pages name="MainPages" id="255"/></ChildItems><Attributes/></Form>"#
        );
        let staged = ibcmd_xml::source_defaults::project_adopted_form_without_snapshot_with_main(
            source.as_bytes(),
            source.as_bytes(),
        )
        .unwrap();
        let main =
            format!(r#"{HEAD}<AutoCommandBar name="FormCommandBar" id="-1"/><Attributes/></Form>"#);
        let pack = |xml: &[u8], edt_stage, adopted_extended| -> anyhow::Result<String> {
            let packed = crate::pack_native_adopted_form_with_bindings_options(
                xml,
                None,
                None,
                None,
                main.as_bytes(),
                edt_stage,
                adopted_extended,
            )?;
            let raw = ibcmd_module_blob::inflate_raw(&packed.blob)?;
            let body = ibcmd_form_body::parse_form_body_plain(std::str::from_utf8(&raw)?)?;
            Ok(body.layout)
        };
        let names = [
            ("12", "0", "AcceptExtendedTooltip"),
            ("12", "0", "SaveExtendedTooltip"),
            ("12", "0", "HistoryExtendedTooltip"),
            ("22", "8", "OrganizationContextMenu"),
            ("12", "0", "OrganizationExtendedTooltip"),
            ("12", "0", "MainPagesExtendedTooltip"),
        ];
        let layout = pack(&staged, true, true)?;
        let ordinary = pack(&staged, false, true)?;
        let edt_without_adoption = pack(&staged, true, false)?;
        assert_eq!(edt_without_adoption, ordinary);
        let numbered = ibcmd_form_body::form_body::with_unidentified_form_items_numbered(&layout)
            .expect("the reader numbers the anonymous service records");
        let identity_class = ibcmd_form_native::FORM_ITEM_NAMESPACE_UUID;
        for (offset, (kind, code, name)) in names.into_iter().enumerate() {
            let service = |id: &str| format!("{{{kind},{id},0,0,0,{code},\"{name}\"");
            assert!(layout.contains(&service("{0}")));
            assert!(ordinary.contains(&service(&format!("{{0,{identity_class}}}"))));
            assert!(numbered.contains(&service(&format!("{{{},{identity_class}}}", 256 + offset))));
        }
        Ok(())
    }

    #[test]
    fn sparse_form_uses_inherited_command_and_attribute_without_declaring_them()
    -> anyhow::Result<()> {
        const HEAD: &str = r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="2.20">"#;
        let declarations = format!(
            r#"{HEAD}
    <AutoCommandBar name="FormCommandBar" id="-1"/>
    <Attributes><Attribute id="7" name="Flag"><Type><v8:Type>xs:boolean</v8:Type></Type></Attribute></Attributes>
    <Commands><Command id="4" name="Run"/></Commands>
</Form>"#
        );
        let sparse = format!(
            r#"{HEAD}
    <AutoCommandBar name="FormCommandBar" id="-1"/>
    <ChildItems>
        <CheckBoxField name="FlagField" id="1"><DataPath>Flag</DataPath><ContextMenu name="FlagMenu" id="2"/><ExtendedTooltip name="FlagTip" id="3"/></CheckBoxField>
        <Button name="RunButton" id="4"><Type>UsualButton</Type><CommandName>Form.Command.Run</CommandName><ExtendedTooltip name="RunTip" id="5"/></Button>
    </ChildItems>
    <Attributes/>
    <BaseForm version="2.20"><AutoCommandBar name="InheritedBar" id="-1"/><Attributes/></BaseForm>
</Form>"#
        );
        assert!(
            crate::compile_native_form_body_through(sparse.as_bytes(), None, None, None).is_err()
        );
        let packed = crate::pack_native_adopted_form_with_bindings(
            sparse.as_bytes(),
            None,
            None,
            None,
            declarations.as_bytes(),
        )?;
        let raw = ibcmd_module_blob::inflate_raw(&packed.blob)?;
        let body = ibcmd_form_body::parse_form_body_plain(std::str::from_utf8(&raw)?)?;
        assert!(body.layout.contains("{1,{7}}"));
        assert!(body.layout.contains(&format!(
            "{{4,{}}}",
            ibcmd_form_native::FORM_COMMAND_NAMESPACE_UUID
        )));
        assert!(!body.trailing[0].contains("Flag"));
        assert_eq!(body.trailing[2].trim(), "{0,0}");
        let main =
            crate::compile_native_form_body_through(declarations.as_bytes(), None, None, None)?;
        let main = ibcmd_form_body::parse_form_body_plain(&main)?;
        let inherited = ibcmd_form_body::form_body::InheritedFormBindingRecords {
            attributes: main.trailing[0].clone(),
            commands: vec![("4".to_owned(), "Run".to_owned())],
            excluded_commands: Default::default(),
            tables: Default::default(),
            choice_parameter_bindings: Default::default(),
        };
        let names = std::collections::BTreeMap::new();
        let collisions = std::collections::BTreeSet::new();
        let dcs = ibcmd_form_body::DcsTypeIndex::default();
        let field_types = std::sync::Arc::new(Default::default());
        let fields = ibcmd_form_body::InformationRegisterFieldReferenceIndex::default();
        let masters = std::sync::Arc::new(Default::default());
        let context = ibcmd_form_body::form_body::FormParseContext::new(
            &names,
            &collisions,
            &dcs,
            &names,
            &field_types,
            &fields,
            &masters,
            None,
            None,
        )
        .with_inherited_bindings(Some(&inherited), None);
        let Some(ibcmd_form_body::form_body::DetailedFormBodyExtraction::Emitted { xml, .. }) =
            ibcmd_form_body::form_body::extract_form_body_xml_from_body_detailed_timed(
                &body, &context, None, None,
            )
        else {
            anyhow::bail!("the sparse adopted form could not be read back");
        };
        assert!(xml.contains("<DataPath>Flag</DataPath>"));
        assert!(xml.contains("<CommandName>Form.Command.Run</CommandName>"));
        assert!(!xml.contains("<Attribute name=\"Flag\""));
        assert!(!xml.contains("<Command name=\"Run\""));
        let modern = |version: &str| {
            crate::pack_native_adopted_form_with_bindings(
                sparse.replace("2.20", version).as_bytes(),
                None,
                None,
                None,
                declarations.replace("2.20", version).as_bytes(),
            )
        };
        for version in ["2.21", "2.22"] {
            let error = modern(version).unwrap_err();
            let reason = format!("{error:#}");
            assert!(
                reason.contains("binds to Flag") || reason.contains("Form.Command.Run"),
                "{reason}"
            );
        }
        Ok(())
    }

    #[test]
    fn local_snapshots_compile_without_external_declarations() -> anyhow::Result<()> {
        for version in ["2.21", "2.22"] {
            let xml = format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{version}">
                <Group>AutoScreenTypeSensitive</Group><AutoCommandBar name="OwnBar" id="-1"/>
                <BaseForm version="{version}"><AutoCommandBar name="BaseBar" id="-1"/></BaseForm>
                </Form>"#
            );
            let packed =
                crate::pack_native_form_body_blob_through(xml.as_bytes(), None, None, None)?;
            let own = crate::parse_form_body_blob(&packed.blob)?;
            let slot = ibcmd_form_body::adopted_base_record_slot(&own).unwrap();
            let base = ibcmd_form_body::parse_form_body_plain(own.trailing[slot].trim())?;
            for part in [&own, &base] {
                assert!(ibcmd_form_body::layout_8_5_1::is_form_body_8_5_1(part));
            }
            let main = format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{version}">
                <AutoCommandBar name="MainBar" id="-1"/></Form>"#
            );
            for inherited in [main.as_bytes(), b"<unread"] {
                let direct = crate::pack_native_adopted_form_with_bindings(
                    xml.as_bytes(),
                    None,
                    None,
                    None,
                    inherited,
                )?;
                assert_eq!(direct.blob, packed.blob);
            }
            if version == "2.22" {
                let edited = xml.replace("</BaseForm>", "<FutureSetting/></BaseForm>");
                let error =
                    super::adopted_form_body(edited.as_bytes(), None, None, None, &packed.blob)
                        .unwrap_err();
                assert!(format!("{error:#}").contains("FutureSetting"), "{error:#}");
            }
        }
        Ok(())
    }

    #[test]
    fn compiles_interceptors_without_a_separate_base_form() {
        for dialect in ["2.20", "2.21", "2.22"] {
            let source = format!(
                r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{dialect}">
    <AutoCommandBar name="FormCommandBar" id="-1"/>
    <Events>
        <Event name="OnCreateAtServer" callType="ChangeAndValidate">ProbeValidate</Event>
        <Event name="OnCreateAtServer" callType="After">ProbeFinish</Event>
    </Events>
    <Attributes/>
</Form>"#
            );
            let body = crate::compile_native_form_body_through(source.as_bytes(), None, None, None)
                .unwrap();
            let id = "9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b";
            assert!(
                body.contains(&format!(
                    r#"{{1,{id},"ProbeValidate",1,0,{id},3,2,"ProbeFinish",1}}"#
                )),
                "{body}"
            );
        }
    }

    fn standalone_command_form(dialect: &str, events: &str, action: &str) -> String {
        format!(
            r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="{dialect}">
    <AutoCommandBar name="FormCommandBar" id="-1"/>
    {events}
    <Attributes/>
    <Commands><Command name="Run" id="1000001">{action}</Command></Commands>
</Form>"#
        )
    }

    const STANDALONE_COMMAND_EVENTS: &str =
        r#"<Events><Event name="OnCreateAtServer" callType="After">ProbeOpen</Event></Events>"#;

    #[test]
    fn unsupported_dialects_cannot_enable_standalone_command_interceptors() {
        for version in ["2.19", "2.23", "", "unknown"] {
            let source = standalone_command_form(
                version,
                STANDALONE_COMMAND_EVENTS,
                r#"<Action callType="After">Finish</Action>"#,
            );
            assert!(super::without_adoption(&source).is_err(), "{version}");
            assert!(
                crate::compile_native_form_body_through(source.as_bytes(), None, None, None)
                    .is_err()
            );
        }
    }

    #[test]
    fn ordinary_layout_and_inherited_declarations_use_the_descriptor_gate() -> anyhow::Result<()> {
        let source = standalone_command_form("2.19", "", "<Action>Run</Action>");
        let xml =
            crate::form::load_8_5_1::form_with_descriptor_version(source.as_bytes(), Some("2.20"))?;
        assert_eq!(xml.as_ref(), source.as_bytes());
        crate::validate_form_xml_document(&xml)?;
        super::parse_template_form(&xml)?;
        crate::inherited_form_table_bindings(&xml)?;
        let body = crate::compile_native_form_body_through(&xml, None, None, None)?;
        assert!(
            ibcmd_form_body::parse_form_body_plain(&body)?.trailing[2].contains(r#""Run",3,0,0,"#)
        );
        Ok(())
    }

    #[test]
    fn adopted_2_22_with_main_form_keeps_both_actions_without_snapshot() -> anyhow::Result<()> {
        let main = br#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.22"/>"#;
        let actions = r#"<Action>Start</Action><Action callType="After">Finish</Action>"#;
        for events in ["", STANDALONE_COMMAND_EVENTS] {
            let source = standalone_command_form("2.22", events, actions);
            let packed = crate::pack_native_adopted_form_with_bindings(
                source.as_bytes(),
                None,
                None,
                None,
                main,
            )?;
            let body = crate::parse_form_body_blob(&packed.blob)?;
            let commands = &body.trailing[2];
            assert!(commands.contains(r#","Start",3,0,0,"#), "{commands}");
            assert!(
                commands.contains(r#",2,0,"Finish",1,0,2,0,0}"#),
                "{commands}"
            );
        }
        Ok(())
    }

    #[test]
    fn standalone_adopted_command_roundtrips_with_or_without_event() -> anyhow::Result<()> {
        use ibcmd_form_body::form_body::{
            DetailedFormBodyExtraction, FormParseContext,
            extract_form_body_xml_from_body_detailed_timed,
        };

        let names = std::collections::BTreeMap::new();
        let collisions = std::collections::BTreeSet::new();
        let dcs = ibcmd_form_body::DcsTypeIndex::default();
        let field_types = std::sync::Arc::new(Default::default());
        let fields = ibcmd_form_body::InformationRegisterFieldReferenceIndex::default();
        let masters = std::sync::Arc::new(Default::default());
        let context = FormParseContext::new(
            &names,
            &collisions,
            &dcs,
            &names,
            &field_types,
            &fields,
            &masters,
            None,
            None,
        );
        for (dialect, call_type, action_slot, binding_slots) in [
            (
                "2.20",
                "After",
                r#","",3,0,0,"#,
                r#",2,0,"ProbeКоманда",1,0,2}"#,
            ),
            ("2.20", "Override", r#","ProbeКоманда",3,0,0,"#, ",1,2,0,2}"),
            // The 8.5 record appends members after the slots.
            (
                "2.21",
                "After",
                r#","",3,0,0,"#,
                r#",2,0,"ProbeКоманда",1,0,"#,
            ),
            ("2.21", "Override", r#","ProbeКоманда",3,0,0,"#, ",1,2,0,"),
        ] {
            let action = format!(r#"<Action callType="{call_type}">ProbeКоманда</Action>"#);
            for events in ["", STANDALONE_COMMAND_EVENTS] {
                let source = standalone_command_form(dialect, events, &action);
                let raw =
                    crate::compile_native_form_body_through(source.as_bytes(), None, None, None)?;
                let body = ibcmd_form_body::parse_form_body_plain(&raw)?;
                let commands = &body.trailing[2];
                assert!(commands.contains(action_slot), "{dialect}: {commands}");
                assert!(commands.contains(binding_slots), "{dialect}: {commands}");
                if dialect != "2.20" {
                    continue;
                }
                let adoption = ibcmd_form_body::adoption_without_base_form(&body.layout)?;
                let Some(DetailedFormBodyExtraction::Emitted { xml, .. }) =
                    extract_form_body_xml_from_body_detailed_timed(
                        &body,
                        &context,
                        Some(&adoption),
                        None,
                    )
                else {
                    anyhow::bail!("the standalone adopted form could not be read back");
                };
                assert!(xml.contains(&action), "{xml}");
                assert!(events.is_empty() || xml.contains("callType=\"After\">ProbeOpen</Event>"));
            }
        }
        Ok(())
    }

    #[test]
    fn standalone_adopted_command_stores_measured_actions_and_refuses_malformed_xml()
    -> anyhow::Result<()> {
        let compile =
            |xml: &str| crate::compile_native_form_body_through(xml.as_bytes(), None, None, None);
        for (action, slot, bindings) in [
            (
                r#"<Action callType="After"/>"#,
                r#","",3,0,0,"#,
                ",1,0,0,2}",
            ),
            (
                r#"<Action>Probe</Action><Action callType="After">Extra</Action>"#,
                r#","Probe",3,0,0,"#,
                r#",2,0,"Extra",1,0,2}"#,
            ),
            (
                r#"<Action callType="ChangeAndValidate">Probe</Action>"#,
                r#","Probe",3,0,0,"#,
                ",1,3,0,2}",
            ),
        ] {
            for events in ["", STANDALONE_COMMAND_EVENTS] {
                let raw = compile(&standalone_command_form("2.20", events, action))?;
                let body = ibcmd_form_body::parse_form_body_plain(&raw)?;
                let commands = &body.trailing[2];
                assert!(commands.contains(slot), "{action}: {commands}");
                assert!(commands.contains(bindings), "{action}: {commands}");
            }
        }
        for (dialect, action) in [
            (
                "2.20",
                r#"<Action callType="After" xmlns="urn:other">Probe</Action>"#,
            ),
            (
                "2.20",
                r#"<Action callType="Override">Probe<Unexpected/></Action>"#,
            ),
            ("2.20", r#"<Action callType="Validate">Probe</Action>"#),
            ("2.21", r#"<Action callType="Validate">Probe</Action>"#),
        ] {
            assert!(
                compile(&standalone_command_form(
                    dialect,
                    STANDALONE_COMMAND_EVENTS,
                    action
                ))
                .is_err(),
                "{dialect} {action}"
            );
        }
        Ok(())
    }

    #[test]
    fn chooses_a_placeholder_distinct_from_existing_handler_names() {
        let source = format!(
            r#"<Form><Events><Event name="OnOpen">{0}0</Event><Event name="OnCreateAtServer" callType="After">ProbeAfter</Event></Events></Form>"#,
            super::STAND_IN
        );
        let (normalized, stand_ins) = super::without_adoption(&source).unwrap();
        let original = format!("{}0", super::STAND_IN);
        let open = format!("{}1", super::STAND_IN);
        let create = format!("{}2", super::STAND_IN);
        assert!(normalized.contains(&format!(">{open}</Event>")));
        assert!(normalized.contains(&format!(">{create}</Event>")));
        assert_eq!(stand_ins.keys().collect::<Vec<_>>(), [&open, &create]);
        assert!(super::with_call_type_blocks("{0,1,0}", &stand_ins).is_err());
        let block = format!(
            r#"{{2,OnOpen,"{open}",OnCreateAtServer,"{create}",1,0,OnOpen,0,1,OnCreateAtServer,0,1}}"#
        );
        assert_eq!(
            super::with_call_type_blocks(&block, &stand_ins).unwrap(),
            format!(
                r#"{{2,OnOpen,"{original}",OnCreateAtServer,"",1,0,OnOpen,0,1,OnCreateAtServer,0,2,"ProbeAfter",1}}"#
            )
        );
    }

    #[test]
    fn adopted_event_padding_does_not_enter_storage() {
        let xml =
            r#"<Form><Events><Event name="OnOpen">  Run  </Event></Events><BaseForm/></Form>"#;
        let (own, bindings) = super::without_adoption(&format!("\u{feff}{xml}")).unwrap();
        assert!(own.starts_with('\u{feff}'));
        assert_eq!(bindings.values().next().unwrap()[0].0, "Run");
        assert_eq!(
            bindings,
            super::without_adoption(&xml.replace("  Run  ", "Run"))
                .unwrap()
                .1
        );
    }

    #[test]
    fn ordinary_2_22_template_must_not_store_a_typed_command_code() {
        let action = r#"<Action callType="ChangeAndValidate">Run</Action>"#;
        let source = standalone_command_form("2.22", "", action);
        assert!(super::parse_template_form(source.as_bytes()).is_err());
        let adopted = source.replace("</Form>", "<BaseForm/></Form>");
        let parsed = super::parse_template_form(adopted.as_bytes()).unwrap();
        assert_eq!(
            parsed.commands[0].actions[0].0,
            Some(super::FormCommandActionCallType::ChangeAndValidate)
        );
        assert!(
            super::parse_template_form(standalone_command_form("2.21", "", action).as_bytes())
                .is_ok()
        );
    }

    #[test]
    fn commented_events_do_not_allocate_stand_ins() {
        let xml = format!("<Form><!--{STANDALONE_COMMAND_EVENTS}--><BaseForm/></Form>");
        let (own, bindings) = super::without_adoption(&xml).unwrap();
        assert!(bindings.is_empty());
        assert!(own.contains(STANDALONE_COMMAND_EVENTS));
    }

    #[test]
    fn template_rejects_repeated_untyped_events() {
        let xml = standalone_command_form(
            "2.20",
            r#"<Events><Event name="OnOpen">A</Event><Event name="OnOpen">B</Event></Events>"#,
            "",
        );
        let err = super::parse_template_form(xml.as_bytes()).unwrap_err();
        assert!(err.to_string().contains("repeated event"));
    }

    #[test]
    fn template_accepts_only_before_interceptors() {
        let xml = standalone_command_form(
            "2.20",
            &STANDALONE_COMMAND_EVENTS.replace("<Events>", "<Events >"),
            "",
        );
        let before = xml.replace("After", "Before");
        let parsed = super::parse_template_form(before.as_bytes()).unwrap();
        assert_eq!(parsed.events[0].handler, "ProbeOpen");
        for mode in ["After", "Override", "ChangeAndValidate", "Other"] {
            let source = xml.replace("After", mode);
            assert!(
                crate::compile_native_form_body_through(source.as_bytes(), None, None, None)
                    .is_err()
            );
            let error = crate::pack_form_body_blob_from_form_xml_base_free_through(
                source.as_bytes(),
                None,
                None,
            )
            .unwrap_err();
            assert!(error.to_string().contains("event interceptor"), "{error:#}");
        }
    }
}
