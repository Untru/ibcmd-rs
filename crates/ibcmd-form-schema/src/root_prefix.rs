//! Required root 49/50 framing before the direct child list. The source
//! writer (`format_form_base_free_template`) and native roots share the
//! fixed header, counted property pairs, events, command set and optional
//! root command bar. The trailing properties begin only after that complete
//! prefix and its declared child pairs, never at an arbitrary suffix match.

use crate::{FormRootPropertyBagSchema, FormRootSettingsStorageSchema};
use std::ops::Range;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormRootMemberKind {
    Integer,
    Uuid,
    Record,
    Other,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormRootPrefixSchema {
    events: usize,
    command_set: usize,
    command_bars: Range<usize>,
    child_count: usize,
    child_pairs: Range<usize>,
}

impl FormRootPrefixSchema {
    pub const TITLE_SLOT: usize = 10;
    const EVENTS_AND_COMMAND_SET: usize = 2;

    pub fn from_raw_layout(
        fields: &[&str],
        mut classify: impl FnMut(usize) -> FormRootMemberKind,
    ) -> Option<Self> {
        use FormRootMemberKind::*;
        if !matches!(fields.first().map(|field| field.trim()), Some("49" | "50")) {
            return None;
        }
        let bag = FormRootPropertyBagSchema::from_raw_layout(
            fields.get(FormRootPropertyBagSchema::COUNT_SLOT).copied(),
            fields.len(),
        )?;
        for slot in 0..FormRootPropertyBagSchema::FIRST_ENTRY_SLOT {
            let expected = if slot == FormRootSettingsStorageSchema::SLOT {
                Uuid
            } else if slot == Self::TITLE_SLOT {
                Record
            } else {
                Integer
            };
            if classify(slot) != expected {
                return None;
            }
        }
        for entry in 0..bag.entry_count() {
            fields
                .get(bag.key_slot(entry))?
                .trim()
                .parse::<usize>()
                .ok()?;
        }
        let events = FormRootPropertyBagSchema::FIRST_ENTRY_SLOT
            .checked_add(bag.entry_count().checked_mul(2)?)?;
        let command_set = events.checked_add(1)?;
        for slot in events..events.checked_add(Self::EVENTS_AND_COMMAND_SET)? {
            if classify(slot) != Record {
                return None;
            }
        }
        let command_bar_presence = events.checked_add(Self::EVENTS_AND_COMMAND_SET)?;
        let bars_start = command_bar_presence.checked_add(1)?;
        // This is the optional root AutoCommandBar's presence flag, not a
        // metadata-object count or a resource ceiling.
        let bars = match fields.get(command_bar_presence)?.trim() {
            "0" => 0,
            "1" => 1,
            _ => return None,
        };
        let child_count = bars_start.checked_add(bars)?;
        for slot in bars_start..child_count {
            if classify(slot) != Record {
                return None;
            }
        }
        let count = fields.get(child_count)?.trim().parse::<usize>().ok()?;
        let child_start = child_count.checked_add(1)?;
        let end = child_start.checked_add(count.checked_mul(2)?)?;
        if end > fields.len() {
            return None;
        }
        for pair in (child_start..end).step_by(2) {
            if classify(pair) != Uuid || classify(pair.checked_add(1)?) != Record {
                return None;
            }
            // Child pairs declare a control's nonzero class identity; the
            // settings-storage UUID in the fixed header may legitimately be nil.
            if uuid::Uuid::parse_str(fields.get(pair)?.trim())
                .ok()?
                .is_nil()
            {
                return None;
            }
        }
        Some(Self {
            events,
            command_set,
            command_bars: bars_start..child_count,
            child_count,
            child_pairs: child_start..end,
        })
    }

    pub const fn events_slot(&self) -> usize {
        self.events
    }
    pub const fn command_set_slot(&self) -> usize {
        self.command_set
    }
    pub fn command_bars(&self) -> Range<usize> {
        self.command_bars.clone()
    }
    pub const fn child_count_slot(&self) -> usize {
        self.child_count
    }
    pub fn child_pairs(&self) -> Range<usize> {
        self.child_pairs.clone()
    }
    pub const fn trailer_start(&self) -> usize {
        self.child_pairs.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(marker: &str, properties: usize, bar: bool, children: usize) -> Vec<String> {
        let mut fields = vec!["0".to_owned(); FormRootPropertyBagSchema::FIRST_ENTRY_SLOT];
        fields[0] = marker.to_owned();
        fields[FormRootSettingsStorageSchema::SLOT] = uuid::Uuid::nil().to_string();
        fields[FormRootPrefixSchema::TITLE_SLOT] = "{0}".to_owned();
        fields[FormRootPropertyBagSchema::COUNT_SLOT] = properties.to_string();
        for key in 0..properties {
            fields.extend([key.to_string(), "{0}".to_owned()]);
        }
        fields.extend([
            "{0}".to_owned(),
            "{0}".to_owned(),
            u8::from(bar).to_string(),
        ]);
        if bar {
            fields.push("{22}".to_owned());
        }
        fields.push(children.to_string());
        for _ in 0..children {
            fields.extend([
                "11111111-1111-4111-8111-111111111111".to_owned(),
                "{4}".to_owned(),
            ]);
        }
        fields
    }

    fn schema(fields: &[String]) -> Option<FormRootPrefixSchema> {
        let fields = fields.iter().map(String::as_str).collect::<Vec<_>>();
        FormRootPrefixSchema::from_raw_layout(&fields, |slot| {
            let Some(value) = fields.get(slot) else {
                return FormRootMemberKind::Other;
            };
            if value.starts_with('{') {
                FormRootMemberKind::Record
            } else if uuid::Uuid::parse_str(value).is_ok() {
                FormRootMemberKind::Uuid
            } else if value.parse::<usize>().is_ok() {
                FormRootMemberKind::Integer
            } else {
                FormRootMemberKind::Other
            }
        })
    }

    #[test]
    fn counted_prefixes_anchor_children_on_both_legacy_roots() {
        for marker in ["49", "50"] {
            for properties in [0, 1, 21] {
                for bar in [false, true] {
                    for children in [0, 201] {
                        let fields = header(marker, properties, bar, children);
                        let result = schema(&fields).unwrap();
                        assert_eq!(result.trailer_start(), fields.len());
                        assert_eq!(result.child_pairs().len(), children * 2);
                        assert_eq!(result.command_bars().len(), usize::from(bar));
                    }
                }
            }
        }
    }

    #[test]
    fn missing_required_fields_and_impossible_counts_are_refused() {
        let fields = header("50", 1, true, 1);
        for removed in 0..FormRootPropertyBagSchema::FIRST_ENTRY_SLOT {
            let mut broken = fields.clone();
            broken.remove(removed);
            assert!(
                schema(&broken).is_none(),
                "removed required member {removed}"
            );
        }
        let correct = schema(&fields).unwrap();
        for slot in [
            FormRootPropertyBagSchema::COUNT_SLOT,
            correct.child_count_slot(),
        ] {
            let mut broken = fields.clone();
            broken[slot] = usize::MAX.to_string();
            assert!(schema(&broken).is_none());
        }
        let mut nil_child = fields;
        nil_child[correct.child_pairs().start] = uuid::Uuid::nil().to_string();
        assert!(schema(&nil_child).is_none());
    }
}
