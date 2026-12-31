//! A command or event has a primary slot (Before 0, Override 2 or
//! ChangeAndValidate 3) and an After slot (1). Missing callType means Before.
//! Last write wins per slot. Export keeps both slots even for one name.
//!
//! Empty command actions clear their slot. Clearing a named After leaves
//! `"",0` in storage. Clearing an absent After does nothing. Empty events
//! are ignored. An event without a handler has no record.
//!
//! Ordinary 2.22 commands keep only the last action, with code 0.
//!
//! Measured on three builds -- 8.3.27.2214 (2.20), 8.5.1.1621 (2.21) and
//! 8.5.4.2145 (2.22) -- for an extension form and an ordinary one, over the
//! tables of `crates/ibcmd-form-writer/tests/fixtures/handler-slots`.
//! On each build, 100 forms of each kind confirmed that an adopted form
//! without BaseForm behaves like one with BaseForm and an extension's own
//! form follows the ordinary rule, including one slot per command on 8.5.4.
//! On each build, 18 command and 18 OnOpen probes inside BaseForm confirmed
//! the same two-slot rule as on the adopted form itself.
//! ExtendedTooltip events follow the same slot rule as other events.

/// The stored call type of a primary `ChangeAndValidate` command action.
pub const CHANGE_AND_VALIDATE_ACTION_CODE: &str = "3";

/// The call type an `<Action>`/`<Event>` element's `callType` attribute names.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub enum FormCommandActionCallType {
    #[default]
    Before,
    After,
    Override,
    ChangeAndValidate,
}

impl FormCommandActionCallType {
    pub fn from_xml(value: &str) -> Option<Self> {
        Some(match value {
            "Before" => Self::Before,
            "After" => Self::After,
            "Override" => Self::Override,
            "ChangeAndValidate" => Self::ChangeAndValidate,
            _ => return None,
        })
    }

    /// The call type a stored slot code names: 0, 1, 2 or 3.
    pub fn from_slot_code(code: &str) -> Option<Self> {
        Some(match code {
            "0" => Self::Before,
            "1" => Self::After,
            "2" => Self::Override,
            CHANGE_AND_VALIDATE_ACTION_CODE => Self::ChangeAndValidate,
            _ => return None,
        })
    }

    /// The name the XML attribute spells.
    pub const fn xml_name(self) -> &'static str {
        match self {
            Self::Before => "Before",
            Self::After => "After",
            Self::Override => "Override",
            Self::ChangeAndValidate => "ChangeAndValidate",
        }
    }

    /// After alone leaves the primary slot empty.
    pub const fn primary_code(self) -> &'static str {
        match self {
            Self::After => Self::Before.slot_code(),
            Self::Before | Self::Override | Self::ChangeAndValidate => self.slot_code(),
        }
    }

    /// The code a stored binding of this call type's slot carries.
    pub const fn slot_code(self) -> &'static str {
        match self {
            Self::Before => "0",
            Self::After => "1",
            Self::Override => "2",
            Self::ChangeAndValidate => CHANGE_AND_VALIDATE_ACTION_CODE,
        }
    }
}

/// The `After` slot of a stored record.
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub enum AfterSlot<S> {
    /// No later binding: the record carries a single one.
    #[default]
    Absent,
    /// A named handler, stored as the later binding `"<handler>",1`.
    Handler(S),
    /// Stored as `"",0`, omitted from XML.
    Cleared,
}

/// The two handler slots of a command or event.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormHandlerSlots<S> {
    primary: Option<(FormCommandActionCallType, S)>,
    after: AfterSlot<S>,
}

impl<S> Default for FormHandlerSlots<S> {
    fn default() -> Self {
        Self {
            primary: None,
            after: AfterSlot::Absent,
        }
    }
}

impl<S> FormHandlerSlots<S> {
    pub fn primary(&self) -> Option<(FormCommandActionCallType, &S)> {
        self.primary
            .as_ref()
            .map(|(call_type, handler)| (*call_type, handler))
    }

    /// The `After` slot's handler, when it names one: a cleared slot names
    /// none.
    pub fn after(&self) -> Option<&S> {
        match &self.after {
            AfterSlot::Handler(handler) => Some(handler),
            AfterSlot::Absent | AfterSlot::Cleared => None,
        }
    }

    /// Whether the last `<After>` element of a command cleared a named one.
    pub fn after_is_cleared(&self) -> bool {
        matches!(self.after, AfterSlot::Cleared)
    }

    /// Neither slot names a handler.
    pub fn is_empty(&self) -> bool {
        self.primary.is_none() && !matches!(self.after, AfterSlot::Handler(_))
    }

    /// The record's binding count: the primary one plus the later one.
    pub fn stored_binding_count(&self) -> usize {
        1 + usize::from(!matches!(self.after, AfterSlot::Absent))
    }

    /// The code the record's primary slot carries, `0` for an empty one.
    pub fn primary_code(&self) -> &'static str {
        self.primary().map_or("0", |(mode, _)| mode.primary_code())
    }
}

impl<S: AsRef<str>> FormHandlerSlots<S> {
    /// Named slots require nonempty handlers. Only the later slot accepts After.
    pub fn from_record(
        primary: Option<(FormCommandActionCallType, S)>,
        after: AfterSlot<S>,
    ) -> Self {
        if let Some((mode, handler)) = &primary {
            debug_assert!(
                *mode != FormCommandActionCallType::After && !handler.as_ref().is_empty()
            );
        }
        if let AfterSlot::Handler(handler) = &after {
            debug_assert!(!handler.as_ref().is_empty());
        }
        Self { primary, after }
    }

    /// A record with a single binding.
    pub fn without_after(primary: Option<(FormCommandActionCallType, S)>) -> Self {
        Self::from_record(primary, AfterSlot::Absent)
    }

    /// A record with a named `After` handler behind the primary one.
    pub fn with_after(primary: Option<(FormCommandActionCallType, S)>, handler: S) -> Self {
        Self::from_record(primary, AfterSlot::Handler(handler))
    }

    /// Primary first, then a named After. Ordinary forms omit callType.
    pub fn exported_actions(
        &self,
        spell_call_types: bool,
    ) -> Vec<(Option<FormCommandActionCallType>, &str)> {
        let mut exported = Vec::with_capacity(self.stored_binding_count());
        if let Some((call_type, handler)) = self.primary() {
            exported.push((spell_call_types.then_some(call_type), handler.as_ref()));
        }
        if let Some(handler) = self.after() {
            exported.push((
                spell_call_types.then_some(FormCommandActionCallType::After),
                handler.as_ref(),
            ));
        }
        exported
    }

    /// The record's later binding -- the handler and its code -- `("", "0")`
    /// for a cleared `After` slot, which the form does not write back.
    pub fn after_binding(&self) -> Option<(&str, &'static str)> {
        match &self.after {
            AfterSlot::Absent => None,
            AfterSlot::Handler(handler) => Some((handler.as_ref(), "1")),
            AfterSlot::Cleared => Some(("", "0")),
        }
    }
}

impl<'a> FormHandlerSlots<&'a str> {
    pub fn from_command_actions(
        actions: impl IntoIterator<Item = (Option<FormCommandActionCallType>, &'a str)>,
    ) -> Self {
        let mut slots = Self::default();
        for (call_type, handler) in actions {
            let call_type = call_type.unwrap_or_default();
            if call_type == FormCommandActionCallType::After {
                if handler.is_empty() {
                    // Ignored while the `After` slot is empty, and it clears a
                    // named one into the record's `"",0` pair.
                    if let AfterSlot::Handler(_) = slots.after {
                        slots.after = AfterSlot::Cleared;
                    }
                } else {
                    slots.after = AfterSlot::Handler(handler);
                }
            } else {
                slots.primary = (!handler.is_empty()).then_some((call_type, handler));
            }
        }
        slots
    }

    /// Empty events leave both slots untouched.
    pub fn from_event_actions(
        actions: impl IntoIterator<Item = (Option<FormCommandActionCallType>, &'a str)>,
    ) -> Self {
        Self::from_command_actions(
            actions
                .into_iter()
                .filter(|(_, handler)| !handler.is_empty()),
        )
    }

    /// Ordinary 2.22 commands keep only the final action.
    pub fn from_last_action(
        actions: impl IntoIterator<Item = (Option<FormCommandActionCallType>, &'a str)>,
    ) -> Self {
        let mut slots = Self::default();
        for (_, handler) in actions {
            slots.primary =
                (!handler.is_empty()).then_some((FormCommandActionCallType::Before, handler));
        }
        slots
    }
}

#[cfg(test)]
mod tests {
    use super::{FormCommandActionCallType as Call, FormHandlerSlots};

    #[test]
    fn each_element_writes_the_slot_of_its_own_call_type() {
        let slots = FormHandlerSlots::from_command_actions([
            (Some(Call::After), "First"),
            (Some(Call::Before), "Second"),
        ]);
        assert_eq!(slots.primary(), Some((Call::Before, &"Second")));
        assert_eq!(slots.after(), Some(&"First"));
        assert_eq!(slots.stored_binding_count(), 2);
    }

    #[test]
    fn the_last_element_of_a_slot_wins_with_its_code() {
        let slots = FormHandlerSlots::from_command_actions([
            (Some(Call::Before), "First"),
            (Some(Call::ChangeAndValidate), "Second"),
            (Some(Call::After), "Third"),
        ]);
        assert_eq!(slots.primary_code(), "3");
        assert_eq!(slots.primary(), Some((Call::ChangeAndValidate, &"Second")));
        assert_eq!(slots.after(), Some(&"Third"));
    }

    #[test]
    fn an_empty_command_element_clears_a_primary_slot_and_a_named_after() {
        let primary = FormHandlerSlots::from_command_actions([
            (Some(Call::Before), "First"),
            (Some(Call::Before), ""),
        ]);
        assert!(primary.is_empty());
        assert_eq!(primary.primary_code(), "0");

        // An empty `After` behind a named one keeps the record's `"",0` pair.
        let cleared = FormHandlerSlots::from_command_actions([
            (Some(Call::After), "First"),
            (Some(Call::After), ""),
        ]);
        assert!(cleared.is_empty());
        assert!(cleared.after_is_cleared());
        assert_eq!(cleared.after_binding(), Some(("", "0")));
        assert_eq!(cleared.stored_binding_count(), 2);

        // While the `After` slot is empty, an empty one is ignored.
        let ignored = FormHandlerSlots::from_command_actions([
            (Some(Call::Before), "First"),
            (Some(Call::After), ""),
        ]);
        assert_eq!(ignored.after_binding(), None);
        assert_eq!(ignored.stored_binding_count(), 1);
    }

    #[test]
    fn an_empty_event_element_is_ignored() {
        let slots = FormHandlerSlots::from_event_actions([
            (Some(Call::Before), "First"),
            (Some(Call::Before), ""),
        ]);
        assert_eq!(slots.primary(), Some((Call::Before, &"First")));
        let none = FormHandlerSlots::from_event_actions([(None, "")]);
        assert!(none.is_empty());
    }

    #[test]
    fn the_same_handler_in_both_slots_is_kept_twice() {
        let slots = FormHandlerSlots::from_event_actions([
            (Some(Call::Before), "Same"),
            (Some(Call::After), "Same"),
        ]);
        assert_eq!(slots.primary(), Some((Call::Before, &"Same")));
        assert_eq!(slots.after(), Some(&"Same"));
        assert_eq!(slots.stored_binding_count(), 2);
    }

    #[test]
    fn the_exported_elements_are_the_primary_one_and_then_after() {
        let slots = FormHandlerSlots::from_event_actions([
            (Some(Call::After), "Later"),
            (Some(Call::ChangeAndValidate), "First"),
        ]);
        assert_eq!(
            slots.exported_actions(true),
            [
                (Some(Call::ChangeAndValidate), "First"),
                (Some(Call::After), "Later"),
            ]
        );
        assert_eq!(
            slots.exported_actions(false),
            [(None, "First"), (None, "Later")]
        );

        // A cleared `After` and an event that names no handler write nothing.
        let cleared = FormHandlerSlots::from_command_actions([
            (Some(Call::After), "First"),
            (Some(Call::After), ""),
        ]);
        assert!(cleared.exported_actions(true).is_empty());
        assert!(
            FormHandlerSlots::<&str>::default()
                .exported_actions(true)
                .is_empty()
        );
    }

    #[test]
    fn the_one_slot_rule_ignores_the_call_type_of_the_last_element() {
        let slots = FormHandlerSlots::from_last_action([
            (Some(Call::Before), "First"),
            (Some(Call::After), "Second"),
        ]);
        assert_eq!(slots.primary(), Some((Call::Before, &"Second")));
        assert_eq!(slots.after(), None);
        assert_eq!(slots.stored_binding_count(), 1);
        let emptied = FormHandlerSlots::from_last_action([
            (Some(Call::Before), "First"),
            (Some(Call::After), ""),
        ]);
        assert!(emptied.is_empty());
    }

    #[test]
    fn slot_codes_name_the_call_types_they_store() {
        for (code, call_type) in [
            ("0", Call::Before),
            ("1", Call::After),
            ("2", Call::Override),
            ("3", Call::ChangeAndValidate),
        ] {
            assert_eq!(Call::from_slot_code(code), Some(call_type));
            assert_eq!(call_type.slot_code(), code);
            assert_eq!(Call::from_xml(call_type.xml_name()), Some(call_type));
        }
        assert_eq!(Call::from_slot_code("4"), None);
    }
}
