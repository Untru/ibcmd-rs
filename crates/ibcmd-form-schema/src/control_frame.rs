//! Complete framing of a canonical managed-form control, including the nested
//! records a tolerant XML reader may otherwise skip. Coordinates follow the
//! existing native writers: format_{field,group,button,decoration}_item,
//! format_table_record/tail and format_table_addition. Short revisions are
//! viewed through the reader's existing revision normalizer before admission.

use crate::{FORM_ABSENT_MEMBER, FormControlKind, FormFieldSchema, FormTableSchema};
use std::ops::Range;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormControlMemberKind {
    Number,
    Record,
    Quoted,
    Absent,
    Other,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormEmbeddedControlKind {
    ContextMenu,
    AutoCommandBar,
    ExtendedTooltip,
    Addition,
    Table,
    Navigator,
}

/// Localized group records written by the paired NativeGroupItem formatter.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormGroupLocalizedTextRole {
    Title,
    TooltipTitle,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormControlFramingSchema {
    family: u8,
    options: Option<usize>,
    offset: usize,
    source: bool,
    navigator: bool,
    children: Range<usize>,
    embedded: Vec<(usize, FormEmbeddedControlKind)>,
}

impl FormControlFramingSchema {
    pub const IDENTITY_SLOT: usize = 1;
    pub const IDENTITY_ID_SLOT: usize = 0;
    pub const IDENTITY_NAMESPACE_SLOT: usize = 1;
    pub const IDENTITY_ARITY: usize = 2;
    /// A generated auxiliary control may carry the native null identity `{0}`.
    /// The record still has to satisfy its complete declared auxiliary role.
    pub fn is_null_auxiliary_identity(fields: &[&str]) -> bool {
        fields == ["0"]
    }
    pub const GROUP_CHILD_COUNT_SLOT: usize = 21;
    const CONDITIONAL_MEMBER_SLOT: usize = 5;
    const SOURCE_FIELD_KIND_SLOT: usize = 5;
    const GROUP_KIND_SLOT: usize = 5;
    const GROUP_TITLE_SLOT: usize = 7;
    const GROUP_TOOLTIP_TITLE_SLOT: usize = 8;

    pub fn from_raw_layout(
        fields: &[&str],
        mut classify: impl FnMut(usize) -> FormControlMemberKind,
    ) -> Option<Self> {
        use FormControlMemberKind::*;
        use FormEmbeddedControlKind::*;
        let family = fields.first()?.trim().parse::<u8>().ok()?;
        let mut c = Cursor {
            fields,
            slot: 0,
            classify: &mut classify,
            embedded: Vec::new(),
        };
        c.members(&[Number, Record, Number])?;
        let flag = if family == 31 {
            3
        } else {
            c.member(Number)?;
            4
        };
        debug_assert_eq!(c.slot, flag);
        let prefix = c.optional_record(None)?;
        let offset = usize::from(prefix.is_some());
        let navigator = family == 22
            && fields.get(Self::GROUP_KIND_SLOT + offset).map(|v| v.trim()) == Some("7");
        let options;
        let children;
        match family {
            22 => {
                c.members(&[
                    Number, Quoted, Record, Record, Number, Number, Number, Number, Number, Number,
                    Number, Record, Record, Record,
                ])?;
                options = c.optional_record(None)?;
                children = c.pairs()?;
                c.members(&[Number, Number])?;
                c.optional_record(Some(ExtendedTooltip))?;
                c.numbers(4)?;
                if navigator && options.is_some() {
                    return None;
                }
            }
            37 => {
                c.members(&[
                    Number, Quoted, Number, Number, Record, Record, Record, Record,
                ])?;
                c.numbers(5)?;
                c.members(&[Record, Record])?;
                c.numbers(9)?;
                c.records(9)?;
                debug_assert_eq!(c.slot, FormFieldSchema::OPTIONS_BASE_SLOT - 1 + offset);
                options = c.optional_record(None)?;
                c.member(Record)?;
                c.optional_record(Some(ContextMenu))?;
                c.members(&[
                    Number, Record, Record, Quoted, Quoted, Record, Number, Number,
                ])?;
                c.optional_record(Some(ExtendedTooltip))?;
                c.numbers(4)?;
                c.controls(Addition)?;
                c.controls(Table)?;
                children = c.slot..c.slot;
            }
            31 => {
                c.members(&[Number, Quoted, Record, Number, Record, Record])?;
                c.numbers(9)?;
                c.records(5)?;
                c.members(&[Number, Record, Number, Record, Quoted, Number, Number])?;
                c.optional_record(Some(ExtendedTooltip))?;
                // Parameter is a scalar quoted U or a typed record.
                c.one_of(&[Quoted, Record])?;
                c.numbers(18)?;
                options = None;
                children = c.slot..c.slot;
            }
            12 => {
                c.members(&[Number, Quoted, Record, Record])?;
                c.numbers(5)?;
                c.records(3)?;
                options = c.optional_record(None)?;
                c.optional_record(Some(ContextMenu))?;
                c.members(&[Number, Number, Record, Number])?;
                c.optional_record(Some(ExtendedTooltip))?;
                c.numbers(9)?;
                children = c.slot..c.slot;
            }
            5 | 6 => {
                c.members(&[Number, Quoted, Record, Record, Number, Number, Number])?;
                options = c.optional_record(None)?;
                c.optional_record(Some(ContextMenu))?;
                c.optional_record(Some(ExtendedTooltip))?;
                c.members(&[Number, Record])?;
                children = c.pairs()?;
                c.numbers(3)?;
                // 8.5 table additions retain a quoted source-addition
                // link after the classic three-member tail. The native
                // selected-rows action panel and its ordinary additions
                // both use this complete revision; rev 5 has no link.
                if family == 6 {
                    c.member(Quoted)?;
                }
            }
            55 => {
                // Fixed table head is already typed by FormTableSchema. Its
                // counted property bag determines where the service items begin.
                let unprefixed = (offset == 1).then(|| {
                    fields
                        .iter()
                        .enumerate()
                        .filter_map(|(slot, value)| {
                            (slot != Self::CONDITIONAL_MEMBER_SLOT).then_some(*value)
                        })
                        .collect::<Vec<_>>()
                });
                let properties = unprefixed.as_deref().unwrap_or(fields);
                let table = FormTableSchema::from_raw_layout("55", "Table", properties)?;
                let (start, end) = table.counted_property_bag_bounds(properties)?;
                let mut keys = std::collections::BTreeSet::new();
                for slot in (start..end).step_by(2) {
                    let raw = properties[slot].trim();
                    let key = raw.parse::<usize>().ok()?;
                    if raw != key.to_string()
                        || !keys.insert(key)
                        || (c.classify)(slot + 1 + offset) != Record
                    {
                        return None;
                    }
                }
                c.slot = end.checked_add(offset)?;
                c.records(2)?;
                c.optional_record(Some(ContextMenu))?;
                c.optional_record(Some(AutoCommandBar))?;
                children = c.pairs()?;
                c.numbers(4)?;
                c.members(&[Record, Quoted, Quoted])?;
                c.numbers(3)?;
                c.optional_record(Some(ExtendedTooltip))?;
                c.numbers(3)?;
                for _ in 0..3 {
                    c.optional_record(Some(Addition))?;
                }
                c.numbers(16)?;
                options = None;
            }
            _ => return None,
        }
        if c.slot != fields.len() {
            return None;
        }
        Some(Self {
            family,
            options,
            offset,
            source: false,
            navigator,
            children,
            embedded: c.embedded,
        })
    }

    /// The source checkbox has one extra empty record before its title.
    /// Its name and discriminator stay in place. Longer stored fields can
    /// also start with an empty title, so require the complete source frame.
    pub fn source_checkbox_placeholder(
        fields: &[&str],
        classify: impl FnMut(usize) -> FormControlMemberKind,
    ) -> Option<usize> {
        const PLACEHOLDER: usize = 9;
        if fields.first()?.trim() != "48"
            || fields.get(Self::SOURCE_FIELD_KIND_SLOT)?.trim() != "3"
            || fields.get(PLACEHOLDER)?.trim() != "{1,0}"
        {
            return None;
        }
        Self::from_source_layout(fields, classify)?;
        Some(PLACEHOLDER)
    }

    /// The compact source writer's group shape is distinguished by its
    /// numeric grouping member where the native control has a tooltip record.
    /// A failed native frame must never fall through to this grammar.
    pub fn from_source_layout(
        fields: &[&str],
        mut classify: impl FnMut(usize) -> FormControlMemberKind,
    ) -> Option<Self> {
        use FormControlMemberKind::*;
        let wrapper = fields.first()?.trim();
        let mut c = Cursor {
            fields,
            slot: 0,
            classify: &mut classify,
            embedded: Vec::new(),
        };
        let family;
        let children;
        let mut options = None;
        match wrapper {
            "22" => {
                family = 22;
                c.members(&[
                    Number, Record, Number, Number, Number, Number, Quoted, Record,
                ])?;
                if (c.classify)(c.slot) == Number {
                    c.numbers(2)?;
                    children = c.pairs()?;
                } else {
                    c.member(Record)?;
                    c.numbers(3)?;
                    if (c.classify)(c.slot) == Number {
                        c.numbers(4)?;
                        c.records(3)?;
                        options = c.optional_record(None)?;
                        children = c.pairs()?;
                    } else {
                        children = c.slot..c.slot;
                    }
                }
            }
            "34" => {
                family = 31;
                // Both source button writers use the local UUID grammar;
                // the extended record has a fixed 59-member property frame.
                c.members(&[
                    Number, Record, Number, Number, Number, Quoted, Record, Number, Record, Record,
                ])?;
                if fields
                    .get(c.slot)
                    .is_some_and(|_| (c.classify)(c.slot) == Number)
                {
                    c.numbers(9)?;
                    c.records(5)?;
                    c.members(&[Number, Record, Number, Record, Quoted])?;
                    c.numbers(3)?;
                    c.records(2)?;
                    c.numbers(19)?;
                    c.member(Record)?;
                    c.numbers(4)?;
                    c.member(Quoted)?;
                } else if fields.get(super::FORM_SHORT_BUTTON_TYPE_SLOT)?.trim() != "0" {
                    return None;
                }
                children = c.slot..c.slot;
            }
            "48" => {
                family = 37;
                let kind = fields.get(Self::SOURCE_FIELD_KIND_SLOT)?.trim();
                if !matches!(kind, "1" | "2" | "3" | "7") {
                    return None;
                }
                c.members(&[
                    Number, Record, Number, Number, Number, Number, Quoted, Number, Number, Record,
                ])?;
                if kind == "3" {
                    c.member(Record)?;
                }
                if kind == "7"
                    || fields
                        .get(c.slot)
                        .is_some_and(|_| (c.classify)(c.slot) == Record)
                {
                    c.records(3)?;
                    c.numbers(5)?;
                    c.records(2)?;
                    c.numbers(5)?;
                    if kind == "7" {
                        c.numbers(18)?;
                    } else if kind == "2"
                        && fields
                            .get(c.slot)
                            .is_some_and(|_| (c.classify)(c.slot) == Number)
                    {
                        c.numbers(14)?;
                        options = Some(c.slot);
                        c.member(Record)?;
                    }
                }
                children = c.slot..c.slot;
            }
            "12" => {
                family = 12;
                if fields.get(5)?.trim() != "1" {
                    return None;
                }
                c.members(&[
                    Number, Record, Number, Number, Number, Number, Quoted, Record, Record, Record,
                ])?;
                children = c.slot..c.slot;
            }
            "6" => {
                family = 5;
                c.members(&[
                    Number, Record, Number, Number, Number, Number, Quoted, Record, Record, Number,
                    Number, Number, Number, Record,
                ])?;
                c.numbers(5)?;
                c.member(Record)?;
                children = c.slot..c.slot;
            }
            "73" => {
                family = 55;
                c.members(&[
                    Number, Record, Number, Number, Number, Quoted, Number, Number, Number, Record,
                ])?;
                if (c.classify)(c.slot) == Number {
                    children = c.pairs()?;
                } else {
                    c.records(2)?;
                    c.numbers(10)?;
                    c.member(Record)?;
                    children = c.slot..c.slot;
                }
            }
            _ => return None,
        }
        let events = fields.len().checked_sub(c.slot)?;
        if !events.is_multiple_of(2) {
            return None;
        }
        while c.slot < fields.len() {
            c.member(Quoted)?;
        }
        Some(Self {
            family,
            options,
            offset: 0,
            source: true,
            navigator: false,
            children,
            embedded: c.embedded,
        })
    }
    /// Property-bag framing shared with the typed reader schemas and the native
    /// group/decoration/addition writers; a braced opaque value is insufficient.
    pub fn options_are_known(tag: FormControlKind, options: &[&str]) -> bool {
        use FormControlKind::*;
        let lead = options.first().map(|v| v.trim());
        match tag {
            UsualGroup => matches!((lead, options.len()), (Some("29"), 29) | (Some("28"), 28)),
            Page => matches!((lead, options.len()), (Some("18"), 20) | (Some("17"), 18)),
            ColumnGroup => lead == Some("2") && options.len() == 12,
            Popup => {
                crate::FormPopupColorSchema::from_raw_layout("22", tag.xml_tag(), options).is_some()
            }
            ButtonGroup => lead == Some("2") && options.len() == 4,
            Pages => matches!((lead, options.len()), (Some("4"), 6) | (Some("3"), 5)),
            CommandBar => lead == Some("1") && options.len() == 3,
            ContextMenu => {
                options.len() == 2
                    && lead == Some("1")
                    && matches!(options.last().map(|v| v.trim()), Some("0" | "1"))
            }
            LabelDecoration | ExtendedTooltip => lead == Some("5") && options.len() == 9,
            PictureDecoration => matches!((lead, options.len()), (Some("4"), 13) | (Some("3"), 12)),
            SearchStringAddition | SearchControlAddition => {
                options.len() == 11 && lead == Some("1")
            }
            ViewStatusAddition => options.len() == 16 && lead == Some("1"),
            _ => false,
        }
    }
    /// Source-only bags are declared by the paired compact writers, not
    /// inferred as alternate revisions of native property tuples.
    pub fn source_options_are_known(tag: FormControlKind, options: &[&str]) -> bool {
        use FormControlKind::*;
        let lead = options.first().map(|v| v.trim());
        match tag {
            InputField => lead == Some("38") && options.len() == 54,
            UsualGroup => lead == Some("38") && options.len() == 49,
            Page | Pages => lead == Some("4") && options.len() == 6,
            AutoCommandBar => lead == Some("1") && options.len() == 4,
            _ => false,
        }
    }
    /// All native groups, including root navigators and auto command bars,
    /// share the two localized fields. A functional prefix shifts both.
    pub fn group_localized_members(&self) -> Option<[(usize, FormGroupLocalizedTextRole); 2]> {
        (self.family == 22 && !self.source).then_some([
            (
                Self::GROUP_TITLE_SLOT + self.offset,
                FormGroupLocalizedTextRole::Title,
            ),
            (
                Self::GROUP_TOOLTIP_TITLE_SLOT + self.offset,
                FormGroupLocalizedTextRole::TooltipTitle,
            ),
        ])
    }
    pub const fn is_navigator(&self) -> bool {
        self.navigator
    }
    pub const fn is_source(&self) -> bool {
        self.source
    }
    pub const fn functional_options_presence_slot(&self) -> usize {
        if self.family == 31 { 3 } else { 4 }
    }
    pub fn conditional_prefix_slot(&self) -> Option<usize> {
        (self.offset != 0).then(|| self.functional_options_presence_slot() + 1)
    }
    pub const fn offset(&self) -> usize {
        self.offset
    }
    pub const fn name_slot(&self) -> usize {
        (if matches!(self.family, 31 | 55) { 5 } else { 6 }) + self.offset
    }
    pub const fn discriminator_slot(&self) -> usize {
        (if self.family == 31 { 4 } else { 5 }) + self.offset
    }
    pub const fn family(&self) -> u8 {
        self.family
    }
    pub const fn options_slot(&self) -> Option<usize> {
        self.options
    }
    pub fn child_pairs(&self) -> Range<usize> {
        self.children.clone()
    }
    pub fn embedded_controls(&self) -> &[(usize, FormEmbeddedControlKind)] {
        &self.embedded
    }
}

struct Cursor<'a, F> {
    fields: &'a [&'a str],
    slot: usize,
    classify: F,
    embedded: Vec<(usize, FormEmbeddedControlKind)>,
}
impl<F: FnMut(usize) -> FormControlMemberKind> Cursor<'_, F> {
    fn member(&mut self, kind: FormControlMemberKind) -> Option<()> {
        self.one_of(&[kind])
    }
    fn one_of(&mut self, kinds: &[FormControlMemberKind]) -> Option<()> {
        let actual = (self.classify)(self.slot);
        // An old revision's documented missing tail members remain absent;
        // the normalizer never inserts them into its fixed prefix.
        if !kinds.contains(&actual)
            && self.fields.get(self.slot).copied() != Some(FORM_ABSENT_MEMBER)
        {
            return None;
        }
        self.slot = self.slot.checked_add(1)?;
        Some(())
    }
    fn members(&mut self, kinds: &[FormControlMemberKind]) -> Option<()> {
        for kind in kinds {
            self.member(*kind)?;
        }
        Some(())
    }
    fn numbers(&mut self, count: usize) -> Option<()> {
        for _ in 0..count {
            self.member(FormControlMemberKind::Number)?;
        }
        Some(())
    }
    fn records(&mut self, count: usize) -> Option<()> {
        for _ in 0..count {
            self.member(FormControlMemberKind::Record)?;
        }
        Some(())
    }
    fn count(&mut self) -> Option<usize> {
        let value = *self.fields.get(self.slot)?;
        let count = if value == FORM_ABSENT_MEMBER {
            0
        } else {
            value.trim().parse().ok()?
        };
        self.slot = self.slot.checked_add(1)?;
        Some(count)
    }
    fn optional_record(&mut self, kind: Option<FormEmbeddedControlKind>) -> Option<Option<usize>> {
        match self.count()? {
            0 => Some(None),
            1 => {
                let slot = self.slot;
                self.member(FormControlMemberKind::Record)?;
                if let Some(kind) = kind {
                    self.embedded.push((slot, kind));
                }
                Some(Some(slot))
            }
            _ => None,
        }
    }
    fn pairs(&mut self) -> Option<Range<usize>> {
        let count = self.count()?;
        let start = self.slot;
        self.slot = start.checked_add(count.checked_mul(2)?)?;
        (self.slot <= self.fields.len()).then_some(start..self.slot)
    }
    fn controls(&mut self, kind: FormEmbeddedControlKind) -> Option<()> {
        let count = self.count()?;
        let end = self.slot.checked_add(count)?;
        if end > self.fields.len() {
            return None;
        }
        while self.slot < end {
            let slot = self.slot;
            self.member(FormControlMemberKind::Record)?;
            self.embedded.push((slot, kind));
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_revision_six_addition_has_one_quoted_link_tail() {
        let mut fields = vec![
            "6",
            "{0}",
            "0",
            "0",
            "0",
            "0",
            "\"Addition\"",
            "{1,0}",
            "{1,0}",
            "1",
            "1",
            "0",
            "1",
            "{1,0}",
            "1",
            "{0}",
            "1",
            "{0}",
            "2",
            "{1,0}",
            "0",
            "3",
            "3",
            "0",
            "\"SourceAddition\"",
        ];
        let read = |fields: &[&str]| {
            FormControlFramingSchema::from_raw_layout(fields, |slot| match fields.get(slot) {
                Some(value) if value.starts_with('{') => FormControlMemberKind::Record,
                Some(value) if value.starts_with('"') => FormControlMemberKind::Quoted,
                Some(value) if value.parse::<i64>().is_ok() => FormControlMemberKind::Number,
                _ => FormControlMemberKind::Other,
            })
        };
        let schema = read(&fields).expect("native revision 6 addition frame");
        assert_eq!(schema.family(), 6);
        assert_eq!(schema.options_slot(), Some(13));
        assert_eq!(
            schema.embedded_controls(),
            &[
                (15, FormEmbeddedControlKind::ContextMenu),
                (17, FormEmbeddedControlKind::ExtendedTooltip)
            ]
        );
        fields[24] = "0";
        assert!(read(&fields).is_none());
        fields.pop();
        assert!(read(&fields).is_none());
        fields[0] = "5";
        assert!(read(&fields).is_some());
        fields.push("\"Extra\"");
        assert!(read(&fields).is_none());
    }
}

#[test]
fn initial_admission_short_button_cannot_retain_an_extended_type() {
    use FormControlMemberKind::*;
    let kinds = [
        Number, Record, Number, Number, Number, Quoted, Record, Number, Record, Record,
    ];
    let mut button = [
        "34", "{1,1}", "0", "0", "0", "Name", "{1,0}", "0", "{1,0}", "{0}",
    ];
    let valid =
        |v: &[&str]| FormControlFramingSchema::from_source_layout(v, |slot| kinds[slot]).is_some();
    assert!(valid(&button));
    button[4] = "1";
    assert!(!valid(&button));
}
