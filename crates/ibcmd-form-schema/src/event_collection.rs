//! Complete event collection grammar shared with the adopted-form reader.
//! Native layout follows format_native_events; source layout follows the
//! compact format_form_root_events writer. Counts are bounded by present fields.
use std::ops::Range;
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct FormEventHandlerSlots {
    pub event: usize,
    pub handler: usize,
    pub code: usize,
    pub first: bool,
}
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormEventCollectionSchema {
    head: Range<usize>,
    bindings: Vec<FormEventHandlerSlots>,
}
impl FormEventCollectionSchema {
    pub const CHANGE_AND_VALIDATE: usize = 3;
    const COUNT: usize = 0;
    const FIRST: usize = 1;
    const HEAD_WIDTH: usize = 2;
    const NATIVE_SECTION_HEADER: usize = 2;
    const TAIL_WIDTH: usize = 3;
    const EXTRA_WIDTH: usize = 2;
    pub fn native(fields: &[&str], call_types: usize) -> Option<Self> {
        Self::parse_native(fields, call_types, false)
    }

    /// A previously stored collection can also have a later binding with
    /// code 3. Initial publication still requires the native layout.
    pub fn stored(fields: &[&str], call_types: usize) -> Option<Self> {
        Self::parse_native(fields, call_types, true)
    }

    /// An unbound later event still occupies a complete handler/code pair. A
    /// pair without a code is damage: skipping it would hide a live handler.
    pub fn empty_later_handler(field: &str, code: &str) -> bool {
        field.trim() == r#""""# && code.trim().parse::<u8>().is_ok()
    }

    fn parse_native(fields: &[&str], call_types: usize, stored: bool) -> Option<Self> {
        let later_types = call_types.min(Self::CHANGE_AND_VALIDATE + usize::from(stored));
        let n = fields.get(Self::COUNT)?.trim().parse::<usize>().ok()?;
        let head_end = Self::FIRST.checked_add(n.checked_mul(Self::HEAD_WIDTH)?)?;
        let mut at = head_end.checked_add(Self::NATIVE_SECTION_HEADER)?;
        if at > fields.len()
            || fields.get(head_end)?.trim() != "1"
            || fields.get(head_end.checked_add(1)?)?.trim() != "0"
        {
            return None;
        }
        let mut bindings = Vec::new();
        for event in (Self::FIRST..head_end).step_by(Self::HEAD_WIDTH) {
            let code = at.checked_add(1)?;
            let count = at.checked_add(2)?;
            let primary = fields.get(code)?.trim().parse::<usize>().ok()?;
            if fields.get(at)?.trim() != fields.get(event)?.trim() || primary >= call_types {
                return None;
            }
            let count = fields
                .get(count)?
                .trim()
                .parse::<usize>()
                .ok()?
                .checked_sub(1)?;
            at = at.checked_add(Self::TAIL_WIDTH)?;
            let end = at.checked_add(count.checked_mul(Self::EXTRA_WIDTH)?)?;
            let change_and_validate = primary == Self::CHANGE_AND_VALIDATE;
            if end > fields.len() {
                return None;
            }
            bindings.push(FormEventHandlerSlots {
                event,
                handler: event.checked_add(1)?,
                code,
                first: true,
            });
            let later_start = bindings.len();
            while at < end {
                let code = at.checked_add(1)?;
                if stored && Self::empty_later_handler(fields[at], fields[code]) {
                    at += Self::EXTRA_WIDTH;
                    continue;
                }
                let later = fields.get(code)?.trim().parse::<usize>().ok()?;
                if later >= later_types
                    || (change_and_validate && (later != 1 || bindings.len() > later_start))
                {
                    return None;
                }
                bindings.push(FormEventHandlerSlots {
                    event,
                    handler: at,
                    code,
                    first: false,
                });
                at = at.checked_add(Self::EXTRA_WIDTH)?;
            }
        }
        (at == fields.len()).then_some(Self {
            head: Self::FIRST..head_end,
            bindings,
        })
    }
    /// Source empty events are {0}; a nonempty source collection has an
    /// extra zero before each tail group. N=1 coincides with native framing.
    pub fn root(fields: &[&str], call_types: usize, source: bool) -> Option<Self> {
        let n = fields.get(Self::COUNT)?.trim().parse::<usize>().ok()?;
        if source && matches!(fields,[mark] if mark.trim()=="0") {
            return Some(Self {
                head: Self::FIRST..Self::FIRST,
                bindings: Vec::new(),
            });
        }
        let head_end = Self::FIRST.checked_add(n.checked_mul(Self::HEAD_WIDTH)?)?;
        let source_groups = source
            && n > 1
            && fields
                .get(head_end.checked_add(Self::NATIVE_SECTION_HEADER + Self::TAIL_WIDTH)?)?
                .trim()
                == "0";
        if !source_groups {
            return Self::native(fields, call_types);
        }
        if call_types == 0 {
            return None;
        }
        if fields.get(head_end)?.trim() != "1" {
            return None;
        }
        let mut at = head_end.checked_add(1)?;
        let mut bindings = Vec::new();
        for event in (Self::FIRST..head_end).step_by(Self::HEAD_WIDTH) {
            let identity = at.checked_add(1)?;
            let code = at.checked_add(2)?;
            let count = at.checked_add(3)?;
            if fields.get(at)?.trim() != "0"
                || fields.get(identity)?.trim() != fields.get(event)?.trim()
                || fields.get(code)?.trim() != "0"
                || fields.get(count)?.trim() != "1"
            {
                return None;
            }
            bindings.push(FormEventHandlerSlots {
                event,
                handler: event.checked_add(1)?,
                code,
                first: true,
            });
            at = at.checked_add(4)?;
        }
        (at == fields.len()).then_some(Self {
            head: Self::FIRST..head_end,
            bindings,
        })
    }
    pub fn event_slots(&self) -> impl Iterator<Item = usize> + Clone {
        self.head.clone().step_by(Self::HEAD_WIDTH)
    }
    pub fn bindings(&self) -> &[FormEventHandlerSlots] {
        &self.bindings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_counts_bind_each_handler_and_reject_unknown_framing() {
        let valid = [
            "1",
            "event",
            "\"primary\"",
            "1",
            "0",
            "event",
            "0",
            "2",
            "\"extra\"",
            "2",
        ];
        let schema = FormEventCollectionSchema::native(&valid, 3).unwrap();
        assert_eq!(schema.event_slots().collect::<Vec<_>>(), vec![1]);
        assert_eq!(schema.bindings().len(), 2);
        for (slot, value) in [
            (0, "999"),
            (3, "2"),
            (4, "1"),
            (5, "other"),
            (6, "3"),
            (7, "0"),
            (9, "3"),
        ] {
            let mut changed = valid;
            changed[slot] = value;
            assert!(FormEventCollectionSchema::native(&changed, 3).is_none());
        }
        assert!(FormEventCollectionSchema::native(&valid[..9], 3).is_none());
        assert!(FormEventCollectionSchema::native(&["18446744073709551615"], 3).is_none());
        assert!(
            FormEventCollectionSchema::native(&["0", "1", "0"], 3)
                .unwrap()
                .bindings()
                .is_empty()
        );
        assert!(FormEventCollectionSchema::native(&["999"], 3).is_none());
    }
    #[test]
    fn compact_source_grammar_requires_source_envelope_and_exact_groups() {
        let source = [
            "2", "a", "\"A\"", "b", "\"B\"", "1", "0", "a", "0", "1", "0", "b", "0", "1",
        ];
        assert_eq!(
            FormEventCollectionSchema::root(&source, 3, true)
                .unwrap()
                .bindings()
                .len(),
            2
        );
        assert!(FormEventCollectionSchema::root(&source, 3, false).is_none());
        assert!(FormEventCollectionSchema::root(&source, 0, true).is_none());
        let mut corrupt = source;
        corrupt[11] = "a";
        assert!(FormEventCollectionSchema::root(&corrupt, 3, true).is_none());
        assert!(FormEventCollectionSchema::root(&["0"], 3, true).is_some());
        assert!(FormEventCollectionSchema::root(&["0"], 3, false).is_none());
    }
}

#[test]
fn initial_admission_checks_later_event_call_types() {
    let mut record = [
        "1", "OnOpen", "First", "1", "0", "OnOpen", "0", "2", "Second", "1",
    ];
    assert!(FormEventCollectionSchema::native(&record, 4).is_some());
    record[9] = "3";
    assert!(FormEventCollectionSchema::stored(&record, 4).is_some());
    assert!(FormEventCollectionSchema::native(&record, 4).is_none());
}

#[test]
fn only_a_stored_cleared_pair_can_follow_change_and_validate_with_code_zero() {
    let mut record = [
        "1",
        "event",
        r#""Keep""#,
        "1",
        "0",
        "event",
        "3",
        "2",
        r#""""#,
        "0",
    ];
    assert!(FormEventCollectionSchema::stored(&record, 4).is_some());
    assert!(FormEventCollectionSchema::native(&record, 4).is_none());
    record[8] = r#""Named""#;
    assert!(FormEventCollectionSchema::stored(&record, 4).is_none());
}

#[test]
fn stored_empty_handlers_consume_pairs_without_using_a_live_slot() {
    let mut record = [
        "1", "event", "A", "1", "0", "event", "3", "3", r#""""#, "2", "B", "1",
    ];
    assert_eq!(
        FormEventCollectionSchema::stored(&record, 4)
            .unwrap()
            .bindings()
            .len(),
        2
    );
    assert!(FormEventCollectionSchema::native(&record, 4).is_none());
    assert!(FormEventCollectionSchema::stored(&record[..11], 4).is_none());
    record[9] = r#""D""#;
    assert!(FormEventCollectionSchema::stored(&record, 4).is_none());
    record[8] = "C";
    record[9] = "1";
    assert!(FormEventCollectionSchema::stored(&record, 4).is_none());
}
