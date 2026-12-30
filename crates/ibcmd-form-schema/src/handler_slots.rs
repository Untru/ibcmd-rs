//! The handler slots a command's `<Action>` list or an event's `<Event>` list
//! writes, and the codes the stored record gives them.
//!
//! The platform stores the handlers of a command and of an event in two
//! slots. The primary one takes `Before` (code 0), `Override` (2) and
//! `ChangeAndValidate` (3); the second one takes `After` (code 1). Every
//! `<Action>`/`<Event>` element writes the slot of its own call type, an
//! element that spells no `callType` is `Before`, the last element of a slot
//! wins (with its code), and an empty handler leaves its slot empty. The
//! record then holds the primary handler and its code, `1 + number of After
//! handlers` as its binding count, and the After handlers as `"<handler>",1`
//! pairs behind it; an event with both slots empty is not stored at all.
//!
//! The one exception is a command of an 8.5.4 (Designer XML 2.22) ordinary
//! form: it keeps a single slot, the last `<Action>` wins whatever its call
//! type says (an empty one too), with code 0 and one binding.
//!
//! Measured on three builds -- 8.3.27.2214 (2.20), 8.5.1.1621 (2.21) and
//! 8.5.4.2145 (2.22) -- for an extension form and an ordinary one, over the
//! 25 element lists of `crates/ibcmd-form-writer/tests/fixtures/handler-slots`.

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

/// The two handler slots of a command's or an event's stored record.
///
/// Built from the XML elements by [`FormHandlerSlots::from_actions`] (the two
/// slots) or [`FormHandlerSlots::from_last_action`] (the one-slot rule of an
/// 8.5.4 ordinary form's command), and from the stored record by
/// [`FormHandlerSlots::new`]. An empty handler is never a slot: both
/// constructors drop it, so `is_empty` answers "neither slot names a handler"
/// and the record's binding count follows from the slots alone.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormHandlerSlots<S> {
    primary: Option<(FormCommandActionCallType, S)>,
    after: Option<S>,
}

impl<S> Default for FormHandlerSlots<S> {
    /// Both slots empty -- the handler type need not be `Default`, so that
    /// `FormHandlerSlots<&str>` has one too.
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl<S> FormHandlerSlots<S> {
    pub const fn new(primary: Option<(FormCommandActionCallType, S)>, after: Option<S>) -> Self {
        Self { primary, after }
    }

    /// The primary slot's call type and handler.
    pub fn primary(&self) -> Option<(FormCommandActionCallType, &S)> {
        self.primary
            .as_ref()
            .map(|(call_type, handler)| (*call_type, handler))
    }

    /// The `After` slot's handler.
    pub fn after(&self) -> Option<&S> {
        self.after.as_ref()
    }

    /// Neither slot names a handler.
    pub fn is_empty(&self) -> bool {
        self.primary.is_none() && self.after.is_none()
    }

    /// The record's binding count: the primary one plus the After one.
    pub fn stored_binding_count(&self) -> usize {
        1 + usize::from(self.after.is_some())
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

impl<'a> FormHandlerSlots<&'a str> {
    /// The two slots of the elements in document order: each writes the slot
    /// of its call type (`None` is `Before`), the last one of a slot wins,
    /// and an empty handler empties it.
    pub fn from_actions(
        actions: impl IntoIterator<Item = (Option<FormCommandActionCallType>, &'a str)>,
    ) -> Self {
        let mut slots = Self::default();
        for (call_type, handler) in actions {
            let call_type = call_type.unwrap_or_default();
            if call_type == FormCommandActionCallType::After {
                slots.after = (!handler.is_empty()).then_some(handler);
            } else {
                slots.primary = (!handler.is_empty()).then_some((call_type, handler));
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
        let slots = FormHandlerSlots::from_actions([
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
        let slots = FormHandlerSlots::from_actions([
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
    fn an_empty_handler_empties_its_slot() {
        let slots = FormHandlerSlots::from_actions([
            (Some(FormCommandActionCallType::Before), "First"),
            (Some(FormCommandActionCallType::After), ""),
        ]);
        assert_eq!(slots.after(), None);
        assert_eq!(slots.stored_binding_count(), 1);
        let empty = FormHandlerSlots::from_actions([(None, "")]);
        assert!(empty.is_empty());
        assert_eq!(empty.primary_code(), "0");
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
