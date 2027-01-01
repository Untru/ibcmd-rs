//! Project only the expected source. The writer knows the command dialect
//! and whether the descriptor or a base snapshot establishes adoption.

pub fn project_form_handler_slots(expected: &[u8]) -> Option<Vec<u8>> {
    project_form_handler_slots_with_adoption(expected, false)
}

/// Extension readback also knows the form descriptor's ObjectBelonging.
pub fn project_form_handler_slots_with_adoption(
    expected: &[u8],
    descriptor_adopted: bool,
) -> Option<Vec<u8>> {
    project_form_handler_slots_with_losses(expected, descriptor_adopted).map(|result| result.xml)
}

pub fn project_form_handler_slots_with_losses(
    expected: &[u8],
    descriptor_adopted: bool,
) -> Option<ibcmd_xml::source_defaults::HandlerProjection> {
    let text = std::str::from_utf8(expected).ok()?;
    let adopted = crate::adopted_form::split_form_base_xml(text)
        .ok()?
        .is_some()
        || descriptor_adopted;
    ibcmd_xml::source_defaults::project_form_handler_slots_with_losses(
        expected,
        ibcmd_xml::source_defaults::FormHandlerListRules {
            spell_call_types: adopted,
            one_slot_commands: crate::commands_keep_one_slot(expected, adopted),
        },
    )
}
