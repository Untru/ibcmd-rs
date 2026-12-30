//! The handler slots a command's `<Action>` list or an event's `<Event>` list
//! writes, and the codes the stored record gives them.
//!
//! The platform stores the handlers of a command and of an event in two
//! slots. The primary one takes `Before` (code 0), `Override` (2) and
//! `ChangeAndValidate` (3); the second one takes `After` (1). Every
//! `<Action>`/`<Event>` element writes the slot of its own call type, an
//! element that spells no `callType` is `Before`, and the last element of a
//! slot wins. The record then holds the primary handler and its code,
//! `1 + number of later bindings` as its binding count, and the later
//! binding behind it.
//!
//! An element without a handler is where commands and events part ways:
//!
//! * a command's empty element of a primary call type clears the primary slot
//!   (an empty name, code 0), and an empty `After` is ignored while the
//!   `After` slot is empty but clears a named one into the record's `"",0`
//!   pair, which is not written back;
//! * an event's empty element is ignored whatever its call type says, so it
//!   neither fills nor clears a slot, and an event that names no handler at
//!   all is not stored.
//!
//! The same handler name in both slots is stored twice and written back
//! twice, each with the call type of its own slot.
//!
//! The one exception is a command of an 8.5.4 (Designer XML 2.22) ordinary
//! form: it keeps a single slot, the last `<Action>` wins whatever its call
//! type says (an empty one too), with code 0 and one binding.
//!
//! Measured on three builds -- 8.3.27.2214 (2.20), 8.5.1.1621 (2.21) and
//! 8.5.4.2145 (2.22) -- for an extension form and an ordinary one, over the
//! tables of `crates/ibcmd-form-writer/tests/fixtures/handler-slots`.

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

    /// The code the record's primary slot carries for this call type. `After`
    /// has no primary slot of its own -- it is stored as a later binding with
    /// [`Self::slot_code`] -- and falls back to the empty slot's `0`.
    pub const fn primary_code(self) -> &'static str {
        match self {
            Self::Before | Self::After => "0",
            Self::Override => "2",
            Self::ChangeAndValidate => CHANGE_AND_VALIDATE_ACTION_CODE,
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
    /// A named handler the last empty `<After>` element of a command cleared:
    /// the record keeps a later binding with an empty name and code 0, and
    /// the form writes no element for it.
    Cleared,
}

/// The two handler slots of a command's or an event's stored record.
///
/// Built from the XML elements by [`FormHandlerSlots::from_command_actions`],
/// [`FormHandlerSlots::from_event_actions`] or
/// [`FormHandlerSlots::from_last_action`] (the one-slot rule of an 8.5.4
/// ordinary form's command), and from the stored record by
/// [`FormHandlerSlots::from_record`]. A slot never names an empty handler:
/// the resolvers drop one, so `is_empty` answers "neither slot names a
/// handler" and the record's binding count follows from the slots alone.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormHandlerSlots<S> {
    primary: Option<(FormCommandActionCallType, S)>,
    after: AfterSlot<S>,
}

impl<S> Default for FormHandlerSlots<S> {
    /// Both slots empty -- the handler type need not be `Default`, so that
    /// `FormHandlerSlots<&str>` has one too.
    fn default() -> Self {
        Self {
            primary: None,
            after: AfterSlot::Absent,
        }
    }
}

impl<S> FormHandlerSlots<S> {
    /// The primary slot's call type and handler.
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
        self.primary
            .as_ref()
            .map_or(FormCommandActionCallType::Before, |(call_type, _)| {
                *call_type
            })
            .primary_code()
    }
}

impl<S: AsRef<str>> FormHandlerSlots<S> {
    /// The slots of a stored record: the primary one (its handler may be
    /// absent) and its later binding.
    ///
    /// The invariant every resolver keeps: a slot never names an empty
    /// handler, and `After` is never a primary call type.
    pub fn from_record(
        primary: Option<(FormCommandActionCallType, S)>,
        after: AfterSlot<S>,
    ) -> Self {
        debug_assert!(
            primary
                .as_ref()
                .is_none_or(
                    |(call_type, handler)| *call_type != FormCommandActionCallType::After
                        && !handler.as_ref().is_empty()
                ),
            "a primary slot names a non-empty handler of a primary call type"
        );
        debug_assert!(
            match &after {
                AfterSlot::Handler(handler) => !handler.as_ref().is_empty(),
                AfterSlot::Absent | AfterSlot::Cleared => true,
            },
            "a named After slot names a non-empty handler"
        );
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

    /// The elements the platform writes back for these slots: the primary one
    /// first and then `After`, each spelling its call type when the form
    /// spells them (`spell_call_types`). An empty primary slot and a cleared
    /// `After` write nothing, so an event that names no handler writes no
    /// element at all.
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
    /// A command's elements in document order: each writes the slot of its
    /// call type (`None` is `Before`) and the last one of a slot wins. An
    /// empty element of a primary call type clears the primary slot; an empty
    /// `After` is ignored while the `After` slot is empty and clears a named
    /// one.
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

    /// An event's elements in document order: an element without a handler is
    /// ignored whatever its call type says, so it neither fills nor clears a
    /// slot; every other one writes the slot of its own call type and the
    /// last one of a slot wins.
    pub fn from_event_actions(
        actions: impl IntoIterator<Item = (Option<FormCommandActionCallType>, &'a str)>,
    ) -> Self {
        let mut slots = Self::default();
        for (call_type, handler) in actions {
            if handler.is_empty() {
                continue;
            }
            if call_type.unwrap_or_default() == FormCommandActionCallType::After {
                slots.after = AfterSlot::Handler(handler);
            } else {
                slots.primary = Some((call_type.unwrap_or_default(), handler));
            }
        }
        slots
    }

    /// The one slot of an 8.5.4 ordinary form's command: the last element
    /// wins whatever its call type says, an empty one too, with `Before`'s
    /// code and a single binding.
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
    use super::*;

    #[test]
    fn each_element_writes_the_slot_of_its_own_call_type() {
        let slots = FormHandlerSlots::from_command_actions([
            (Some(FormCommandActionCallType::After), "First"),
            (Some(FormCommandActionCallType::Before), "Second"),
        ]);
        assert_eq!(
            slots.primary(),
            Some((FormCommandActionCallType::Before, &"Second"))
        );
        assert_eq!(slots.after(), Some(&"First"));
        assert_eq!(slots.stored_binding_count(), 2);
    }

    #[test]
    fn the_last_element_of_a_slot_wins_with_its_code() {
        let slots = FormHandlerSlots::from_command_actions([
            (Some(FormCommandActionCallType::Before), "First"),
            (Some(FormCommandActionCallType::ChangeAndValidate), "Second"),
            (Some(FormCommandActionCallType::After), "Third"),
        ]);
        assert_eq!(slots.primary_code(), "3");
        assert_eq!(
            slots.primary(),
            Some((FormCommandActionCallType::ChangeAndValidate, &"Second"))
        );
        assert_eq!(slots.after(), Some(&"Third"));
    }

    #[test]
    fn an_empty_command_element_clears_a_primary_slot_and_a_named_after() {
        let primary = FormHandlerSlots::from_command_actions([
            (Some(FormCommandActionCallType::Before), "First"),
            (Some(FormCommandActionCallType::Before), ""),
        ]);
        assert!(primary.is_empty());
        assert_eq!(primary.primary_code(), "0");

        // An empty `After` behind a named one keeps the record's `"",0` pair.
        let cleared = FormHandlerSlots::from_command_actions([
            (Some(FormCommandActionCallType::After), "First"),
            (Some(FormCommandActionCallType::After), ""),
        ]);
        assert!(cleared.is_empty());
        assert!(cleared.after_is_cleared());
        assert_eq!(cleared.after_binding(), Some(("", "0")));
        assert_eq!(cleared.stored_binding_count(), 2);

        // While the `After` slot is empty, an empty one is ignored.
        let ignored = FormHandlerSlots::from_command_actions([
            (Some(FormCommandActionCallType::Before), "First"),
            (Some(FormCommandActionCallType::After), ""),
        ]);
        assert_eq!(ignored.after_binding(), None);
        assert_eq!(ignored.stored_binding_count(), 1);
    }

    #[test]
    fn an_empty_event_element_is_ignored() {
        let slots = FormHandlerSlots::from_event_actions([
            (Some(FormCommandActionCallType::Before), "First"),
            (Some(FormCommandActionCallType::Before), ""),
        ]);
        assert_eq!(
            slots.primary(),
            Some((FormCommandActionCallType::Before, &"First"))
        );
        let none = FormHandlerSlots::from_event_actions([(None, "")]);
        assert!(none.is_empty());
    }

    #[test]
    fn the_same_handler_in_both_slots_is_kept_twice() {
        let slots = FormHandlerSlots::from_event_actions([
            (Some(FormCommandActionCallType::Before), "Same"),
            (Some(FormCommandActionCallType::After), "Same"),
        ]);
        assert_eq!(
            slots.primary(),
            Some((FormCommandActionCallType::Before, &"Same"))
        );
        assert_eq!(slots.after(), Some(&"Same"));
        assert_eq!(slots.stored_binding_count(), 2);
    }

    #[test]
    fn the_exported_elements_are_the_primary_one_and_then_after() {
        let slots = FormHandlerSlots::from_event_actions([
            (Some(FormCommandActionCallType::After), "Later"),
            (Some(FormCommandActionCallType::ChangeAndValidate), "First"),
        ]);
        assert_eq!(
            slots.exported_actions(true),
            [
                (Some(FormCommandActionCallType::ChangeAndValidate), "First"),
                (Some(FormCommandActionCallType::After), "Later"),
            ]
        );
        assert_eq!(
            slots.exported_actions(false),
            [(None, "First"), (None, "Later")]
        );

        // A cleared `After` and an event that names no handler write nothing.
        let cleared = FormHandlerSlots::from_command_actions([
            (Some(FormCommandActionCallType::After), "First"),
            (Some(FormCommandActionCallType::After), ""),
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
            (Some(FormCommandActionCallType::Before), "First"),
            (Some(FormCommandActionCallType::After), "Second"),
        ]);
        assert_eq!(
            slots.primary(),
            Some((FormCommandActionCallType::Before, &"Second"))
        );
        assert_eq!(slots.after(), None);
        assert_eq!(slots.stored_binding_count(), 1);
        let emptied = FormHandlerSlots::from_last_action([
            (Some(FormCommandActionCallType::Before), "First"),
            (Some(FormCommandActionCallType::After), ""),
        ]);
        assert!(emptied.is_empty());
    }

    #[test]
    fn slot_codes_name_the_call_types_they_store() {
        for (code, call_type) in [
            ("0", FormCommandActionCallType::Before),
            ("1", FormCommandActionCallType::After),
            ("2", FormCommandActionCallType::Override),
            ("3", FormCommandActionCallType::ChangeAndValidate),
        ] {
            assert_eq!(
                FormCommandActionCallType::from_slot_code(code),
                Some(call_type)
            );
            assert_eq!(call_type.slot_code(), code);
            assert_eq!(
                FormCommandActionCallType::from_xml(call_type.xml_name()),
                Some(call_type)
            );
        }
        assert_eq!(FormCommandActionCallType::from_slot_code("4"), None);
    }
}
