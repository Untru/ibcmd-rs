//! What the form reader and the 8.5 down-conversion read of an adopted
//! form's body: its event block, every handler of every event with its
//! call type code, and the slot of its base form record; and the adoption
//! model the form writer spells ([`FormAdoption`], [`FormBaseForm`]), with
//! the constructor of an adopted form that keeps no base form record
//! ([`adoption_without_base_form`]). From `src/mssql_dump/form_extension.rs`,
//! which keeps the constructors that read the root (`form_adoption`,
//! `FormBaseForm::from_document`).

use std::cell::RefCell;
use std::collections::BTreeMap;

use anyhow::Result;
use ibcmd_1c_text::{
    parse_1c_quoted_string_with_len, scan_1c_braced_value, split_1c_braced_fields,
};
use ibcmd_form_schema::{FormControlFramingSchema, FormControlKind};

use crate::ParsedFormBodyBlob;
use crate::form_body::{
    FormAutoCommandBar, FormBodyEvent, FormChildItem, FormCommand, form_event_name_from_identifier,
};
use crate::layout_8_5_1::group_event_name_8_5_1;

/// One handler of one event, as stored.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FormEventBinding {
    pub event: String,
    pub handler: String,
    pub code: u8,
}

pub(super) const CHANGE_AND_VALIDATE: u8 =
    ibcmd_form_schema::FormEventCollectionSchema::CHANGE_AND_VALIDATE as u8;
pub const CALL_TYPES: [&str; 4] = ["Before", "After", "Override", "ChangeAndValidate"];

/// A complete quoted handler token. Bytes after its closing quote are
/// unsupported data, rather than part of the event record we can discard.
fn parse_event_handler(field: &str) -> Option<String> {
    let token = field.trim();
    let (handler, consumed) = parse_1c_quoted_string_with_len(token)?;
    (consumed == token.len()).then_some(handler)
}

/// Older writers appended named bindings in source order. Decode their
/// actual codes without assigning them to the importer's two slots.
pub(super) fn later_event_code(primary: u8, flag: &str, has_later: bool) -> Option<u8> {
    let code = flag.trim().parse::<u8>().ok()?;
    (usize::from(code) < CALL_TYPES.len()
        && (primary != CHANGE_AND_VALIDATE || (!has_later && code == 1)))
        .then_some(code)
}

/// The bindings of the event block `field`, in stored order: an event's first
/// handler (when it has one), then its further handlers.
pub fn parse_form_event_block(field: &str) -> Option<Vec<FormEventBinding>> {
    let fields = split_1c_braced_fields(field.trim(), 0)?;
    parse_event_fields(&fields)
}

fn parse_event_fields(fields: &[&str]) -> Option<Vec<FormEventBinding>> {
    let count: usize = fields.first()?.trim().parse().ok()?;
    if count == 0 || count > fields.len() || fields.len() < 3 + 5 * count {
        return None;
    }
    let mut first = Vec::with_capacity(count);
    for index in 0..count {
        let event = fields.get(1 + 2 * index)?.trim();
        let handler = parse_event_handler(fields.get(2 + 2 * index)?)?;
        first.push((event, handler));
    }
    let mut at = 1 + 2 * count;
    if fields.get(at)?.trim() != "1" || fields.get(at + 1)?.trim() != "0" {
        return None;
    }
    at += 2;
    let mut out = Vec::new();
    for (event, handler) in first {
        if fields.get(at)?.trim() != event {
            return None;
        }
        let code: u8 = fields.get(at + 1)?.trim().parse().ok()?;
        let handlers: usize = fields.get(at + 2)?.trim().parse().ok()?;
        if handlers == 0 || usize::from(code) >= CALL_TYPES.len() {
            return None;
        }
        let change_and_validate = code == CHANGE_AND_VALIDATE;
        if change_and_validate && handler.is_empty() {
            return None;
        }
        at += 3;
        if !handler.is_empty() {
            out.push(FormEventBinding {
                event: event.to_owned(),
                handler,
                code,
            });
        }
        let later_start = out.len();
        for _ in 1..handlers {
            let extra = parse_event_handler(fields.get(at)?)?;
            let flag = fields.get(at + 1)?;
            at += 2;
            if extra.is_empty() {
                flag.trim().parse::<u8>().ok()?;
                continue;
            }
            let later = later_event_code(code, flag, out.len() > later_start)?;
            out.push(FormEventBinding {
                event: event.to_owned(),
                handler: extra,
                code: later,
            });
        }
    }
    (at == fields.len()).then_some(out)
}

/// The trailing section of an adopted form that holds its base form record.
pub fn adopted_base_record_slot(body: &ParsedFormBodyBlob) -> Option<usize> {
    let flag = body.trailing.get(5)?.trim();
    let base = body.trailing.get(6)?.trim();
    if flag != "1" || !base.starts_with('{') {
        return None;
    }
    Some(6)
}

pub fn adoption_event_name(identifier: &str) -> Option<&'static str> {
    form_event_name_from_identifier(identifier).or_else(|| group_event_name_8_5_1(identifier))
}
/// What the writer spells for an adopted form beyond its body, read once by
/// the root's `form_extension::form_adoption` and handed to the writer of the
/// form.
#[derive(Debug)]
pub struct FormAdoption {
    /// Live bindings in exportable collections, read before model filtering.
    pub stored_events: Vec<FormEventBinding>,
    /// Ordered records for dump validation, keyed by control name (empty for the root).
    pub event_blocks: RefCell<BTreeMap<String, Vec<FormBodyEvent>>>,
    /// Default for command handlers on the adopted form. A verified action's
    /// stored call type takes precedence.
    pub command_call_type: Option<&'static str>,
    /// The base form the extension adopted, written.
    pub base_form: Option<FormBaseForm>,
}

impl FormAdoption {
    /// The embedded base spells call types on both commands and events.
    pub fn for_base_form() -> Self {
        Self {
            stored_events: Vec::new(),
            event_blocks: Default::default(),
            command_call_type: Some(CALL_TYPES[0]),
            base_form: None,
        }
    }

    /// Hands every event handler of the form's model its call type, and every
    /// command handler the form's: the writer then spells `callType` where
    /// the model says so.
    pub fn mark(
        &self,
        events: &mut [FormBodyEvent],
        auto_command_bar: Option<&mut FormAutoCommandBar>,
        child_items: &mut [FormChildItem],
        commands: &mut [FormCommand],
    ) {
        self.event_blocks.borrow_mut().clear();
        self.mark_events("", events);
        if let Some(command_bar) = auto_command_bar {
            self.mark_items(&mut command_bar.child_items);
        }
        self.mark_items(child_items);
        for command in commands {
            // The call type of each action is the one its slot stores; the
            // adoption only decides whether the XML spells it at all.
            command.spells_call_types = self.command_call_type.is_some();
        }
    }

    /// The 8.5 pass supplies a group's events after the main item walk.
    pub fn mark_events(&self, owner: &str, events: &mut [FormBodyEvent]) {
        if events.is_empty() {
            return;
        }
        if self.base_form.is_none() && self.command_call_type.is_some() {
            self.event_blocks
                .borrow_mut()
                .insert(owner.to_owned(), events.to_vec());
        }
        for event in events {
            event.call_type = event
                .stored_code
                .and_then(|code| CALL_TYPES.get(usize::from(code)).copied());
        }
    }

    /// Every item's own events and its tooltip's, down the item tree (context
    /// menus, command bars and additions are items of it).
    fn mark_items(&self, items: &mut [FormChildItem]) {
        for item in items {
            // The dedicated menu writer emits only its child items. The
            // short bar writer emits no children at all.
            if item.auto_command_bar_empty_element {
                continue;
            }
            if FormControlKind::from_xml_tag(item.tag) == Some(FormControlKind::ContextMenu) {
                self.mark_items(&mut item.child_items);
                continue;
            }
            self.mark_events(&item.name, &mut item.events);
            if let Some(tooltip) = item.extended_tooltip.as_mut() {
                self.mark_events(&tooltip.name, &mut tooltip.events);
            }
            self.mark_items(&mut item.child_items);
        }
    }
}

/// The base form an adopted form carries, written as a document of its own:
/// what `<BaseForm version="…">` encloses, one level deeper.
#[derive(Debug)]
pub struct FormBaseForm {
    /// The dialect of the document, `2.20` or `2.21`.
    pub version: &'static str,
    /// The children of the document's root as written: CRLF lines at the
    /// root's indentation.
    pub children: String,
}

/// The generic item reader sees direct collections. Only selected owners
/// also read collections inside their options. Keep this inventory independent
/// of the filtered model so losing a whole supported block still fails.
#[derive(Clone, Copy, Default)]
enum EventOwner {
    #[default]
    Root,
    Control(FormControlKind),
    Options(FormControlKind),
    Unpublished,
}

impl EventOwner {
    fn nested(self, fields: &[&str]) -> Self {
        use ibcmd_format_schema::form::{FormWrapperKind, form_wrapper_kind};
        let inside = match self {
            Self::Control(kind) => Self::Options(kind),
            other => other,
        };
        let Some(identity) = fields
            .get(FormControlFramingSchema::IDENTITY_SLOT)
            .and_then(|value| split_1c_braced_fields(value.trim(), 0))
        else {
            return inside;
        };
        let Some(class) = identity.get(FormControlFramingSchema::IDENTITY_NAMESPACE_SLOT) else {
            return inside;
        };
        if !class
            .trim()
            .eq_ignore_ascii_case(crate::form_body::FORM_ITEM_TYPE_UUID)
        {
            return inside;
        }
        if identity
            .get(FormControlFramingSchema::IDENTITY_ID_SLOT)
            .is_none_or(|id| id.trim() == "0")
        {
            return Self::Unpublished;
        }
        let Some(wrapper) = fields.first().map(|field| field.trim()) else {
            return inside;
        };
        // The discriminator is unchanged when 8.5 appends tail members.
        let tag = crate::form_body::normalized_form_child_item_tag(fields).or_else(|| {
            let (revision, _) = crate::layout_8_5_1::item_revision(wrapper)?;
            crate::form_body::form_child_item_tag(revision, fields)
        });
        if let Some(kind) = tag.and_then(FormControlKind::from_xml_tag) {
            return Self::Control(kind);
        }
        // A service tooltip has the decoration wrapper but no standalone tag.
        if form_wrapper_kind(wrapper) == Some(FormWrapperKind::Decoration)
            && !matches!(
                self,
                Self::Control(FormControlKind::ContextMenu | FormControlKind::AutoCommandBar)
            )
        {
            return Self::Control(FormControlKind::ExtendedTooltip);
        }
        Self::Unpublished
    }

    fn requires(self, bindings: &[FormEventBinding]) -> bool {
        use FormControlKind::*;
        match self {
            Self::Root => true,
            // Nonempty nested bars still undergo owner/order checking in mark_items.
            Self::Control(ContextMenu | AutoCommandBar) | Self::Unpublished => false,
            Self::Control(_) => true,
            Self::Options(
                InputField | HTMLDocumentField | LabelDecoration | PictureDecoration
                | ExtendedTooltip,
            ) => true,
            Self::Options(UsualGroup) => bindings
                .iter()
                .all(|b| group_event_name_8_5_1(&b.event).is_some()),
            // The collection reader emits unknown canonical UUIDs verbatim.
            // Field-level bindings such as OnChange live outside this bag.
            Self::Options(
                kind @ (Pages
                | LabelField
                | PictureField
                | SpreadSheetDocumentField
                | CalendarField
                | GraphicalSchemaField
                | PlannerField
                | ChartField
                | GanttChartField),
            ) => bindings.iter().all(|b| {
                ibcmd_format_schema::form_events::form_child_collection_event_name(
                    kind.xml_tag(),
                    &b.event,
                )
                .is_some()
                    || ibcmd_format_schema::form::is_canonical_uuid(&b.event)
            }),
            Self::Options(_) => false,
        }
    }
}

/// Walk the complete stored envelope. Return whether every binding uses
/// its default slot, or None if the previous call modes cannot be read.
pub fn visit_form_handler_slots(
    plain: &str,
    mut visit: impl FnMut(&str, &str, &'static str),
) -> Option<bool> {
    use ibcmd_1c_text::{
        register_brace_jumps, scan_1c_braced_value, split_1c_braced_fields as fields,
    };
    use ibcmd_form_schema::{
        FormBodyEnvelopeSchema, FormBodyFieldRole, FormCommandActionCallType, FormCommandSchema,
        FormEventCollectionSchema, form_body_section_records,
    };
    let plain = plain.trim_start_matches('\u{feff}').trim();
    let _jumps = register_brace_jumps([plain]);
    if scan_1c_braced_value(plain, 0)? != plain.len() {
        return None;
    }
    let envelope = fields(plain, 0)?;
    let schema = FormBodyEnvelopeSchema::from_raw(envelope.first()?, envelope.len())?;
    let section = |role| {
        let index = schema.roles().iter().position(|&r| r == role)?;
        envelope.get(index).copied()
    };
    let mut defaults = true;
    let mut binding = |owner: &str, handler: &str, code: &str, first: bool| {
        let mode = FormCommandActionCallType::from_slot_code(code.trim())?;
        defaults &= first && mode == FormCommandActionCallType::Before;
        if handler.trim() != r#""""# {
            visit(owner.trim(), handler.trim(), mode.xml_name());
        }
        Some(())
    };
    let commands = fields(section(FormBodyFieldRole::Commands)?, 0)?;
    let span = form_body_section_records(FormBodyFieldRole::Commands, &commands)?;
    for command in &commands[span] {
        let record = fields(command, 0)?;
        for (index, (handler, code)) in FormCommandSchema::initial_bindings(&record)?.enumerate() {
            binding(
                record[FormCommandSchema::NAME_SLOT],
                handler,
                code,
                index == 0,
            )?;
        }
    }
    let root = fields(section(FormBodyFieldRole::Layout)?, 0)?;
    schema.root_kind(root.first()?)?;
    let mut layouts = vec![root];
    while let Some(members) = layouts.pop() {
        if let Some(events) = FormEventCollectionSchema::stored(&members, CALL_TYPES.len()) {
            for slot in events.bindings() {
                binding(
                    members[slot.event],
                    members[slot.handler],
                    members[slot.code],
                    slot.first,
                )?;
            }
        }
        for member in members.into_iter().filter(|s| s.starts_with('{')) {
            layouts.push(fields(member, 0)?);
        }
    }
    Some(defaults)
}

/// Stored handler modes per owner and event, including identical duplicates
/// that the ordinary XML model merges. Read the original layout for 8.5
/// group events and the projected command records for the command schema.
pub type FormHandlerBindings = BTreeMap<(String, String), Vec<&'static str>>;

pub fn form_handler_bindings(layout: &str, trailing: &[String]) -> FormHandlerBindings {
    use crate::form_body::{extract_form_body_commands, parse_form_child_item_name};
    use ibcmd_format_schema::form_events::{
        form_child_collection_event_name, form_child_event_name_from_identifier,
    };

    let mut result = FormHandlerBindings::new();
    let _jumps = ibcmd_1c_text::register_brace_jumps([layout]);
    let mut pending = vec![(layout, EventOwner::Root, String::new())];
    while let Some((block, parent, mut owner)) = pending.pop() {
        let Some(fields) = split_1c_braced_fields(block, 0) else {
            continue;
        };
        if let Some(bindings) = parse_event_fields(&fields) {
            for binding in bindings {
                let id = binding.event.trim_matches('"');
                let event = match parent {
                    EventOwner::Control(kind) | EventOwner::Options(kind) => {
                        form_child_collection_event_name(kind.xml_tag(), id)
                    }
                    _ => None,
                }
                .or_else(|| form_child_event_name_from_identifier(id))
                .or_else(|| adoption_event_name(id))
                .unwrap_or(id);
                result
                    .entry((owner.clone(), event.to_owned()))
                    .or_default()
                    .push(CALL_TYPES[usize::from(binding.code)]);
            }
            continue;
        }
        let scope = parent.nested(&fields);
        if let EventOwner::Control(kind) = scope
            && let Some(wrapper) = fields.first()
        {
            let wrapper = wrapper.trim();
            let revision =
                crate::layout_8_5_1::item_revision(wrapper).map_or(wrapper, |(legacy, _)| legacy);
            owner = parse_form_child_item_name(revision, &fields)
                .unwrap_or_else(|| kind.xml_tag().to_owned());
        }
        for field in fields {
            let field = field.trim();
            if field.starts_with('{') {
                pending.push((field, scope, owner.clone()));
            }
        }
    }
    let empty = BTreeMap::new();
    for command in extract_form_body_commands(trailing, &empty, &empty) {
        let actions = command.slots.exported_actions(true);
        let event = ibcmd_form_schema::FormCommandSchema::ACTION_XML_NAME.to_owned();
        for (mode, _) in actions {
            if let Some(mode) = mode {
                result
                    .entry((command.name.clone(), event.clone()))
                    .or_default()
                    .push(mode.xml_name());
            }
        }
    }
    result
}

/// The adoption facts of an adopted form that keeps no base form record
/// (ServiceDesk's adopted `CommonForm.СвязанныеДокументы`, fixture
/// `native-evidence/extension-form-interceptors`): the call types its event
/// blocks store, `Before` on its commands, no `<BaseForm>`. An event block
/// whose head is recognized but whose tail is not is refused rather than
/// read as `Before`.
pub fn adoption_without_base_form(layout: &str) -> Result<FormAdoption> {
    let mut stored_events = Vec::new();
    let mut parents = Vec::<(usize, EventOwner)>::new();
    for (start, _) in layout.match_indices('{') {
        let Some(end) = scan_1c_braced_value(layout, start) else {
            continue;
        };
        let block = &layout[start..end];
        let Some(fields) = split_1c_braced_fields(block, 0) else {
            continue;
        };
        while parents.last().is_some_and(|(limit, _)| *limit <= start) {
            parents.pop();
        }
        let owner = parents.last().map(|(_, owner)| *owner).unwrap_or_default();
        parents.push((end, owner.nested(&fields)));
        let Some(identifier) = fields.get(1) else {
            continue;
        };
        let id = identifier.trim().trim_matches('"');
        if fields
            .first()
            .is_none_or(|count| count.trim().parse::<usize>().is_err())
        {
            continue;
        }
        let known = adoption_event_name(id).is_some();
        if !known
            && !ibcmd_1c_text::is_uuid_text(id)
            && ibcmd_format_schema::form_events::form_child_event_name_from_identifier(id).is_none()
        {
            continue;
        }
        if let Some(bindings) = parse_form_event_block(block) {
            if !owner.requires(&bindings) {
                continue;
            }
            stored_events.extend(bindings);
        } else if known {
            anyhow::bail!("unsupported or malformed adopted form event block for {identifier}");
        }
    }
    Ok(FormAdoption {
        stored_events,
        ..FormAdoption::for_base_form()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form_body::{FormExtendedTooltip, format_form_body_close_xml};

    fn event(name: &str, handler: &str, stored_code: Option<u8>) -> FormBodyEvent {
        FormBodyEvent {
            name: name.to_owned(),
            handler: handler.to_owned(),
            stored_code,
            call_type: None,
        }
    }

    #[test]
    fn borrowed_collection_requires_unknown_event_uuids() {
        let class = ibcmd_format_schema::form::FORM_ITEM_CLASS_UUID;
        let known = "526c501f-ed3f-4db4-8731-fd0324707501";
        let unknown = "11111111-2222-4333-8444-555555555555";
        let read = |id: &str| {
            let block = format!(r#"{{2,{known},"First",{id},"Keep",1,0,{known},0,1,{id},2,1}}"#);
            let layout = format!(r#"{{22,{{1,{class}}},0,0,0,3,"Group",{{3,1,{block},2,0}}}}"#);
            adoption_without_base_form(&layout).unwrap().stored_events
        };
        let bindings = read(unknown);
        assert_eq!(bindings.len(), 2);
        assert_eq!(bindings[1].event, unknown);
        assert_eq!(bindings[1].handler, "Keep");
        assert!(read("invalid").is_empty());
    }

    #[test]
    fn service_owners_do_not_hide_live_child_bindings() {
        let id = "fe115cc8-9e33-4684-a166-bd5136fe7a9f";
        let class = ibcmd_format_schema::form::FORM_ITEM_CLASS_UUID;
        let block = |name: &str| format!(r#"{{1,{id},"{name}",1,0,{id},2,1}}"#);
        let child = format!(r#"{{37,{{1,{class}}},0,0,0,2,"Field",{}}}"#, block("Keep"));
        for (kind, tag, empty) in [
            (8, "ContextMenu", false),
            (9, "AutoCommandBar", true),
            (9, "AutoCommandBar", false),
        ] {
            let children = if empty {
                String::new()
            } else {
                format!(",{child}")
            };
            let service = format!(
                r#"{{22,{{2,{class}}},0,0,0,{kind},"Service",{}{children}}}"#,
                block("ServiceOnly")
            );
            let adoption = adoption_without_base_form(&service).unwrap();
            if empty {
                assert!(adoption.stored_events.is_empty());
            } else {
                assert_eq!(adoption.stored_events.len(), 1);
                assert_eq!(adoption.stored_events[0].handler, "Keep");
            }
            let mut service = FormChildItem {
                tag,
                name: "Service".into(),
                auto_command_bar_empty_element: empty,
                events: vec![event("OnChange", "ServiceOnly", Some(2))],
                ..Default::default()
            };
            if !empty {
                service.child_items.push(FormChildItem {
                    tag: "InputField",
                    name: "Field".into(),
                    events: vec![event("OnChange", "Keep", Some(2))],
                    ..Default::default()
                });
            }
            adoption.mark(&mut [], None, &mut [service], &mut []);
            let owners = adoption.event_blocks.borrow();
            assert_eq!(owners.contains_key("Service"), kind == 9 && !empty);
            assert_eq!(owners.contains_key("Field"), !empty);
        }
    }

    #[test]
    fn only_exported_option_collections_are_required_in_addition_to_direct_events() {
        let class = ibcmd_format_schema::form::FORM_ITEM_CLASS_UUID;
        let field = "fe115cc8-9e33-4684-a166-bd5136fe7a9f";
        let click = "da8dfb86-c5d1-4e35-a8a4-01b167a60ad3";
        for revision in [37, 48] {
            for kind in [7, 15, 16, 17, 20] {
                let layout = format!(
                    r#"{{{revision},{{1,{class}}},0,0,0,{kind},"Control",{{3,0,0,0,0,{{1,{click},"Clicked",1,0,{click},0,1}}}},{{1,{field},"Changed",1,0,{field},0,1}}}}"#
                );
                let adoption = adoption_without_base_form(&layout).unwrap();
                let names = adoption
                    .stored_events
                    .iter()
                    .map(|e| e.handler.as_str())
                    .collect::<Vec<_>>();
                assert!(names.contains(&"Changed"));
                assert_eq!(names.contains(&"Clicked"), kind == 15, "{layout}");
            }
        }
    }

    #[test]
    fn pages_options_are_checked_even_if_the_model_loses_the_entire_block() {
        let class = ibcmd_format_schema::form::FORM_ITEM_CLASS_UUID;
        let id = "526c501f-ed3f-4db4-8731-fd0324707501";
        let block = format!(r#"{{1,{id},"Keep",1,0,{id},2,2,"",0}}"#);
        let group =
            |kind| format!(r#"{{22,{{1,{class}}},0,0,0,{kind},"Group",{{3,1,{block},2,0}}}}"#);
        let pages = adoption_without_base_form(&group(3)).unwrap();
        assert_eq!(pages.stored_events.len(), 1);
        assert_eq!(pages.stored_events[0].handler, "Keep");
        for kind in [0, 1, 2, 4, 5, 6, 8, 9] {
            assert!(
                adoption_without_base_form(&group(kind))
                    .unwrap()
                    .stored_events
                    .is_empty()
            );
        }
    }

    #[test]
    fn marks_the_call_type_of_a_known_handler_down_the_item_tree() {
        let adoption = adoption_without_base_form("").unwrap();
        let mut events = vec![
            event("OnOpen", "Shared", Some(0)),
            event("x", "Shared", None),
        ];
        let mut item = FormChildItem::default();
        item.events.push(event("OnChange", "Shared", Some(2)));
        let nested = FormChildItem {
            extended_tooltip: Some(FormExtendedTooltip {
                events: vec![event("Click", "Shared", Some(1))],
                ..FormExtendedTooltip::default()
            }),
            ..FormChildItem::default()
        };
        item.child_items.push(nested);
        let mut items = vec![item];
        adoption.mark(&mut events, None, &mut items, &mut []);
        assert_eq!(events[0].call_type, Some("Before"));
        assert_eq!(events[1].call_type, None);
        assert_eq!(items[0].events[0].call_type, Some("Override"));
        let tooltip = items[0].child_items[0].extended_tooltip.as_ref().unwrap();
        assert_eq!(tooltip.events[0].call_type, Some("After"));
    }

    #[test]
    fn the_base_form_closes_the_document_one_level_deeper() {
        let base = FormBaseForm {
            version: "2.20",
            children: "\t<Events>\r\n\
                       \t\t<Event name=\"OnOpen\" callType=\"Before\">П</Event>\r\n\
                       \t</Events>\r\n"
                .to_owned(),
        };
        assert_eq!(
            format_form_body_close_xml(Some(&base)),
            "\t<BaseForm version=\"2.20\">\r\n\
             \t\t<Events>\r\n\
             \t\t\t<Event name=\"OnOpen\" callType=\"Before\">П</Event>\r\n\
             \t\t</Events>\r\n\
             \t</BaseForm>\r\n\
             </Form>"
        );
        let empty = FormBaseForm {
            version: "2.21",
            children: String::new(),
        };
        assert_eq!(
            format_form_body_close_xml(Some(&empty)),
            "\t<BaseForm version=\"2.21\"/>\r\n</Form>"
        );
        assert_eq!(format_form_body_close_xml(None), "</Form>");
    }

    #[test]
    fn the_base_form_keeps_multiline_localized_content() {
        for value in ["First\r\n  Second", "\r\n\r\n\tFirst", "\r\n  \r\n"] {
            let content = format!("<v8:content>{value}</v8:content>");
            let base = FormBaseForm {
                version: "2.21",
                children: format!(
                    "\t<Title>\r\n\t\t<v8:item>\r\n\t\t\t{content}\r\n\t\t</v8:item>\r\n\t</Title>\r\n"
                ),
            };
            let output = format_form_body_close_xml(Some(&base));
            assert!(
                output.contains(&format!("\t\t\t\t{content}\r\n")),
                "{output}"
            );
        }
    }

    #[test]
    fn a_count_beyond_the_fields_is_no_event_block() {
        assert!(parse_form_event_block("{18446744073709551615,e,\"h\",1,0,e,0,1}").is_none());
    }

    #[test]
    fn first_handler_token_must_be_consumed_completely() {
        assert!(parse_form_event_block(r#"{1,e,"Handler"UNMODELED,1,0,e,0,1}"#).is_none());
    }

    #[test]
    fn additional_handler_token_must_be_consumed_completely() {
        assert!(
            parse_form_event_block(r#"{1,e,"",1,0,e,0,2,"AfterHandler"UNMODELED,1}"#).is_none()
        );
    }

    #[test]
    fn complete_handler_tokens_keep_whitespace_and_doubled_quotes() {
        let bindings =
            parse_form_event_block(r#"{1,e, "First""Handler" ,1,0,e,0,2, "After""Handler" ,1}"#)
                .unwrap();
        assert_eq!(bindings[0].handler, "First\"Handler");
        assert_eq!(bindings[1].handler, "After\"Handler");
    }

    #[test]
    fn reads_every_handler_of_an_interceptor_block() {
        let block = "{3,3ccc650e-f631-4cae-8e33-3eaac610b5f9,\"Перед\",52dbb775-1631-4fd5-8c55-1615b5881dac,\
                     \"Вместо\",9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,\"\",1,0,\
                     3ccc650e-f631-4cae-8e33-3eaac610b5f9,0,1,52dbb775-1631-4fd5-8c55-1615b5881dac,2,1,\
                     9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,0,2,\"После\",1}";
        let bindings = parse_form_event_block(block).unwrap();
        let spelled = bindings
            .iter()
            .map(|b| (b.handler.as_str(), CALL_TYPES[usize::from(b.code)]))
            .collect::<Vec<_>>();
        assert_eq!(
            spelled,
            vec![
                ("Перед", "Before"),
                ("Вместо", "Override"),
                ("После", "After")
            ]
        );
        assert_eq!(bindings[2].event, "9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b");
    }

    #[test]
    fn a_configuration_block_reads_one_handler_per_event() {
        let block = "{1,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,\"ПриСозданииНаСервере\",1,0,\
                     9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,0,1}";
        assert_eq!(parse_form_event_block(block).unwrap().len(), 1);
        assert!(parse_form_event_block("{1,x,\"h\",1,0,y,0,1}").is_none());
    }

    #[test]
    fn reads_the_native_change_and_validate_before_an_after_handler() {
        let block = r#"{1,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,"Validate",1,0,9f2e5ddb-3492-4f5d-8f0d-416b8d1d5c5b,3,2,"Finish",1}"#;
        let bindings = parse_form_event_block(block).unwrap();
        assert_eq!(bindings.len(), 2);
        assert_eq!(
            CALL_TYPES[usize::from(bindings[0].code)],
            "ChangeAndValidate"
        );
        assert_eq!(CALL_TYPES[usize::from(bindings[1].code)], "After");
        assert!(parse_form_event_block(&block.replace(",3,2,", ",4,2,")).is_none());
        assert!(parse_form_event_block(&block.replace("\"Finish\",1", "\"Finish\",0")).is_none());
    }
}
