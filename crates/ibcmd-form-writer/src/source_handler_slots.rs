//! A source `Form.xml` with its handler lists projected onto the shape the
//! platform writes back.
//!
//! The projection itself is
//! [`ibcmd_xml::source_defaults::project_form_handler_slots`], which walks the
//! document; the rules it applies are this writer's own: whether the source is
//! an extension's adopted form (by descriptor or snapshot) and whether the form
//! keeps a single command slot ([`crate::commands_keep_one_slot`]).

use anyhow::{Context, Result, ensure};
use ibcmd_1c_text::{brace_list::fields, format_1c_string};
use ibcmd_form_schema::{FormCommandSchema, FormEventCollectionSchema, FormHandlerSlots};

/// The source `Form.xml` with every handler list replaced by the list the
/// platform writes back for it, or `None` when nothing changes.
///
/// The platform stores a command's and an event's handlers in two slots and
/// writes the primary one first and then `After`, each element with the call
/// type of its own slot. An extension's adopted form spells that call type and
/// keeps both slots; an ordinary form writes the same elements without it, and
/// a command of an 8.5.4 (Designer XML 2.22) ordinary form keeps a single
/// slot. Only the expected source is ever projected.
pub fn project_form_handler_slots(expected: &[u8]) -> Option<Vec<u8>> {
    project_form_handler_slots_with_adoption(expected, false)
}

/// Extension readback also knows the form descriptor's ObjectBelonging.
pub fn project_form_handler_slots_with_adoption(
    expected: &[u8],
    descriptor_adopted: bool,
) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(expected).ok()?;
    let adopted = crate::adopted_form::split_form_base_xml(text)
        .ok()?
        .is_some()
        || descriptor_adopted;
    ibcmd_xml::source_defaults::project_form_handler_slots(
        expected,
        ibcmd_xml::source_defaults::FormHandlerListRules {
            spell_call_types: adopted,
            one_slot_commands: crate::commands_keep_one_slot(expected, adopted),
        },
    )
}

// Ordinary XML omits callType. Read the physical bindings back while
// the writer still has the resolved source slots and their owner.
pub(super) fn verify_command_slots(record: &str, expected: FormHandlerSlots<&str>) -> Result<()> {
    let (members, _) = fields(record, 0).context("invalid compiled form command")?;
    let members =
        FormCommandSchema::initial_members(&members).context("invalid command bindings")?;
    let primary = expected.primary().map_or("", |(_, name)| *name);
    let code = FormCommandSchema::PRIMARY_ACTION_CALL_TYPE_SLOT;
    let later =
        FormCommandSchema::later_action_members(members).context("missing command trailer")?;
    ensure!(
        members[FormCommandSchema::PRIMARY_ACTION_SLOT] == format_1c_string(primary)
            && members[code] == expected.primary_code()
            && members[FormCommandSchema::ACTION_BINDING_COUNT_SLOT]
                == expected.stored_binding_count().to_string()
            && match (later, expected.after_binding()) {
                ([], None) => true,
                ([name, mode], Some((handler, call_type))) =>
                    *name == format_1c_string(handler) && *mode == call_type,
                _ => false,
            },
        "compiled command handler bindings differ from source slots"
    );
    Ok(())
}

pub(super) fn verify_event_slots(
    record: &str,
    expected: &[(&str, FormHandlerSlots<&str>)],
) -> Result<()> {
    let (members, _) = fields(record, 0).context("invalid compiled form events")?;
    let schema = FormEventCollectionSchema::native(&members, ibcmd_form_body::CALL_TYPES.len())
        .context("invalid event bindings")?;
    let stored = schema.bindings().iter().map(|slot| {
        (
            members[slot.event],
            slot.first,
            members[slot.handler].to_owned(),
            members[slot.code],
        )
    });
    let wanted = expected.iter().flat_map(|(id, slots)| {
        let primary = slots.primary().map_or("", |(_, name)| *name);
        std::iter::once((*id, true, format_1c_string(primary), slots.primary_code())).chain(
            slots
                .after_binding()
                .map(|(handler, code)| (*id, false, format_1c_string(handler), code)),
        )
    });
    ensure!(
        stored.eq(wanted),
        "compiled event handler bindings differ from source slots"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibcmd_form_schema::FormCommandActionCallType as Call;

    #[test]
    fn equal_untyped_exports_do_not_prove_the_stored_codes() {
        for (wanted, other) in [
            (Call::After, Call::Before),
            (Call::Override, Call::ChangeAndValidate),
        ] {
            let form = |mode: Call| {
                format!(
                    r#"<Form xmlns="http://v8.1c.ru/8.3/xcf/logform" version="2.20"><AutoCommandBar name="FormCommandBar" id="-1"/><Events><Event name="OnOpen" callType="{0}">Open</Event></Events><Commands><Command name="Run" id="1000001"><Action callType="{0}">Run</Action></Command></Commands></Form>"#,
                    mode.xml_name()
                )
            };
            let source = form(wanted);
            let altered = form(other);
            assert_eq!(
                project_form_handler_slots(source.as_bytes()).unwrap(),
                project_form_handler_slots(altered.as_bytes()).unwrap()
            );
            let expected = FormHandlerSlots::from_command_actions([(Some(wanted), "Run")]);
            let expected_event = FormHandlerSlots::from_event_actions([(Some(wanted), "Open")]);
            for (xml, valid) in [(source, true), (altered, false)] {
                let raw = crate::compile_native_form_body_through(xml.as_bytes(), None, None, None)
                    .unwrap();
                let body = ibcmd_form_body::parse_form_body_plain(&raw).unwrap();
                let commands = ibcmd_1c_text::brace_list::fields(&body.trailing[2], 0)
                    .unwrap()
                    .0;
                assert_eq!(verify_command_slots(commands[2], expected).is_ok(), valid);
                let event = ibcmd_format_schema::form_events::form_event_uuid("Form", "", "OnOpen")
                    .unwrap();
                let start = body.layout.find(&format!("{{1,{event},")).unwrap();
                let (_, end) = ibcmd_1c_text::brace_list::fields(&body.layout, start).unwrap();
                assert_eq!(
                    verify_event_slots(&body.layout[start..end], &[(event, expected_event)])
                        .is_ok(),
                    valid
                );
            }
        }
    }
}
