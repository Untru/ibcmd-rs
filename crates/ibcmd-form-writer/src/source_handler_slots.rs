//! A source `Form.xml` with its handler lists projected onto the shape the
//! platform writes back.
//!
//! The projection itself is
//! [`ibcmd_xml::source_defaults::project_form_handler_slots`], which walks the
//! document; the rules it applies are this writer's own: whether the source is
//! an extension's adopted form (by descriptor or snapshot) and whether the form
//! keeps a single command slot ([`crate::commands_keep_one_slot`]).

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
