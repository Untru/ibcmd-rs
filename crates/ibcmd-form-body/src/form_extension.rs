//! What the form reader and the 8.5 down-conversion read of an adopted
//! form's body: its event block, every handler of every event with its
//! call type code, and the slot of its base form record; and the adoption
//! model the form writer spells ([`FormAdoption`], [`FormBaseForm`]), with
//! the constructor of an adopted form that keeps no base form record
//! ([`adoption_without_base_form`]). From `src/mssql_dump/form_extension.rs`,
//! which keeps the constructors that read the root (`form_adoption`,
//! `FormBaseForm::from_document`).

use std::collections::BTreeMap;

use anyhow::Result;
use ibcmd_1c_text::{
    parse_1c_quoted_string_with_len, scan_1c_braced_value, split_1c_braced_fields,
};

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

pub(super) const OVERRIDE: u8 = 2;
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

/// The bindings of the event block `field`, in stored order: an event's first
/// handler (when it has one), then its further handlers.
pub fn parse_form_event_block(field: &str) -> Option<Vec<FormEventBinding>> {
    let fields = split_1c_braced_fields(field.trim(), 0)?;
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
        if change_and_validate && (handler.is_empty() || handlers > 2) {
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
        for _ in 1..handlers {
            let extra = parse_event_handler(fields.get(at)?)?;
            let code: u8 = fields.get(at + 1)?.trim().parse().ok()?;
            if code >= CHANGE_AND_VALIDATE || (change_and_validate && code != 1) {
                return None;
            }
            at += 2;
            out.push(FormEventBinding {
                event: event.to_owned(),
                handler: extra,
                code,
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

/// Call types of the handlers of a form body: by event and handler, and by
/// handler alone for an event whose name the block does not spell. Each list
/// keeps the stored order, so a handler the body binds to one event twice --
/// in both slots -- answers with the call type of each binding in turn
/// (`handler-slots` rows `[["Before","First"],["After","First"]]`, exported as
/// two elements, `Before` first).
#[derive(Debug, Default)]
pub struct EventCallTypes {
    conflict: Option<(String, String)>,
    by_event: BTreeMap<(String, String), Vec<&'static str>>,
    by_handler: BTreeMap<String, Vec<&'static str>>,
}

impl EventCallTypes {
    /// An event lookup has no control identity. It is safe only when every
    /// block with the same key has the same ordered sequence of call types.
    pub fn checked(self) -> Result<Self> {
        if let Some((event, handler)) = &self.conflict {
            anyhow::bail!(
                "conflicting stored call types for {event}/{handler} across event blocks"
            );
        }
        Ok(self)
    }

    /// Every call type the body stores for `handler` bound to the event
    /// `event` (its XML name), in stored order; empty when it binds none.
    pub fn occurrences(&self, event: &str, handler: &str) -> &[&'static str] {
        self.by_event
            .get(&(event.to_owned(), handler.to_owned()))
            .or_else(|| {
                self.by_handler
                    .get(handler)
                    .filter(|types| types.windows(2).all(|pair| pair[0] == pair[1]))
            })
            .map_or(&[], Vec::as_slice)
    }

    /// The call type of `handler` bound to `event`, when every binding of it
    /// stores the same one.
    pub fn get(&self, event: &str, handler: &str) -> Option<&'static str> {
        let stored = self.occurrences(event, handler);
        let (first, rest) = stored.split_first()?;
        rest.iter()
            .all(|call_type| call_type == first)
            .then_some(*first)
    }

    /// The call type of the `occurrence`-th binding of `handler` to `event`,
    /// in stored order. A handler the body binds once answers for every
    /// occurrence of it; one it binds in both slots answers each with the call
    /// type of its own slot.
    pub fn occurrence(
        &self,
        event: &str,
        handler: &str,
        occurrence: usize,
    ) -> Option<&'static str> {
        let stored = self.occurrences(event, handler);
        stored.get(occurrence).or_else(|| stored.first()).copied()
    }

    #[cfg(test)]
    fn handler(handler: &str, call_type: &'static str) -> Self {
        let mut map = Self::default();
        map.by_handler.insert(handler.to_owned(), vec![call_type]);
        map
    }
}

pub fn adoption_event_name(identifier: &str) -> Option<&'static str> {
    form_event_name_from_identifier(identifier).or_else(|| group_event_name_8_5_1(identifier))
}
/// Call types over every event block of the form body text. One procedure
/// may intercept two events under two call types (fixture
/// `adopted/form_events_shared`: `Before` on OnOpen, `After` on BeforeClose),
/// so the event is part of the key.
pub fn form_event_call_types(text: &str) -> EventCallTypes {
    let mut found = EventCallTypes::default();
    let bytes = text.as_bytes();
    for (start, byte) in bytes.iter().enumerate() {
        if *byte != b'{' {
            continue;
        }
        let Some(end) = scan_1c_braced_value(text, start) else {
            continue;
        };
        let Some(bindings) = parse_form_event_block(&text[start..end]) else {
            continue;
        };
        let mut block = BTreeMap::<_, Vec<_>>::new();
        for binding in bindings {
            let identifier = binding.event.trim().trim_matches('"').to_owned();
            let event = adoption_event_name(&identifier).map_or(identifier, str::to_owned);
            let call_type = CALL_TYPES[usize::from(binding.code)];
            block
                .entry((event, binding.handler))
                .or_default()
                .push(call_type);
        }
        for (key, types) in block {
            if let Some(previous) = found.by_event.get(&key) {
                if previous != &types {
                    found.conflict = Some(key);
                }
                continue;
            }
            found
                .by_handler
                .entry(key.1.clone())
                .or_default()
                .extend(&types);
            found.by_event.insert(key, types);
        }
    }
    found
}

/// What the writer spells for an adopted form beyond its body, read once by
/// the root's `form_extension::form_adoption` and handed to the writer of the
/// form.
#[derive(Debug)]
pub struct FormAdoption {
    /// The call type of every event handler of the form.
    pub call_types: EventCallTypes,
    /// Default for command handlers on the adopted form. A verified action's
    /// stored call type takes precedence.
    pub command_call_type: Option<&'static str>,
    /// The base form the extension adopted, written.
    pub base_form: Option<FormBaseForm>,
}

impl FormAdoption {
    /// The stored call type of an event restored by a dialect-specific writer.
    pub fn event_call_type(&self, event: &str, handler: &str) -> Option<&'static str> {
        self.call_types.get(event, handler)
    }
    /// The stored call type of the `occurrence`-th binding of `handler` to
    /// `event`, in the body's stored order: a handler the body binds in both
    /// slots carries the call type of its own slot in each occurrence.
    pub fn event_call_type_at(
        &self,
        event: &str,
        handler: &str,
        occurrence: usize,
    ) -> Option<&'static str> {
        self.call_types.occurrence(event, handler, occurrence)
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
        self.mark_events(events);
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

    fn mark_events(&self, events: &mut [FormBodyEvent]) {
        // The model lists a handler once per binding, in the body's stored
        // order: two bindings of one handler to one event take the call type
        // of their own slot, not the one the other slot stores.
        let mut marked = BTreeMap::new();
        for event in events {
            let occurrence = marked
                .entry((event.name.clone(), event.handler.clone()))
                .or_insert(0_usize);
            event.call_type = self
                .call_types
                .occurrence(&event.name, &event.handler, *occurrence);
            *occurrence += 1;
        }
    }

    /// Every item's own events and its tooltip's, down the item tree (context
    /// menus, command bars and additions are items of it).
    fn mark_items(&self, items: &mut [FormChildItem]) {
        for item in items {
            self.mark_events(&mut item.events);
            if let Some(tooltip) = item.extended_tooltip.as_mut() {
                self.mark_events(&mut tooltip.events);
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

/// The adoption facts of an adopted form that keeps no base form record
/// (ServiceDesk's adopted `CommonForm.СвязанныеДокументы`, fixture
/// `native-evidence/extension-form-interceptors`): the call types its event
/// blocks store, `Before` on its commands, no `<BaseForm>`. An event block
/// whose head is recognized but whose tail is not is refused rather than
/// read as `Before`.
pub fn adoption_without_base_form(layout: &str) -> Result<FormAdoption> {
    for (start, _) in layout.match_indices('{') {
        let Some(end) = scan_1c_braced_value(layout, start) else {
            continue;
        };
        let block = &layout[start..end];
        let Some(fields) = split_1c_braced_fields(block, 0) else {
            continue;
        };
        let Some(identifier) = fields.get(1) else {
            continue;
        };
        if adoption_event_name(identifier.trim().trim_matches('"')).is_some()
            && fields
                .first()
                .is_some_and(|count| count.trim().parse::<usize>().is_ok())
            && parse_form_event_block(block).is_none()
        {
            anyhow::bail!("unsupported or malformed adopted form event block for {identifier}");
        }
    }
    Ok(FormAdoption {
        call_types: form_event_call_types(layout).checked()?,
        // `Before`.
        command_call_type: Some(CALL_TYPES[0]),
        base_form: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form_body::{FormExtendedTooltip, format_form_body_close_xml};

    fn event(name: &str, handler: &str) -> FormBodyEvent {
        FormBodyEvent {
            name: name.to_owned(),
            handler: handler.to_owned(),
            call_type: None,
        }
    }

    #[test]
    fn marks_the_call_type_of_a_known_handler_down_the_item_tree() {
        let adoption = FormAdoption {
            call_types: EventCallTypes::handler("Перед", "Before"),
            command_call_type: Some("Before"),
            base_form: None,
        };
        let mut events = vec![event("OnOpen", "Перед"), event("x", "y")];
        let mut item = FormChildItem::default();
        item.events.push(event("OnChange", "Перед"));
        let nested = FormChildItem {
            extended_tooltip: Some(FormExtendedTooltip {
                events: vec![event("Click", "Перед")],
                ..FormExtendedTooltip::default()
            }),
            ..FormChildItem::default()
        };
        item.child_items.push(nested);
        let mut items = vec![item];
        adoption.mark(&mut events, None, &mut items, &mut []);
        assert_eq!(events[0].call_type, Some("Before"));
        assert_eq!(events[1].call_type, None);
        assert_eq!(items[0].events[0].call_type, Some("Before"));
        let tooltip = items[0].child_items[0].extended_tooltip.as_ref().unwrap();
        assert_eq!(tooltip.events[0].call_type, Some("Before"));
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
