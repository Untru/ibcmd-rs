//! Complete managed-form envelopes: the source writer's seven fields and
//! the native ten-field records measured in the 22,646-form stand corpus.
//! Layout members remain owned by the existing root 49/50/59 schemas.

use std::ops::Range;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormBodyFieldRole {
    Revision,
    Layout,
    Module,
    Attributes,
    Parameters,
    Commands,
    NavigationPanel,
    CommandBar,
    AdoptionFlag,
    BaseForm,
}

use FormBodyFieldRole::*;

const SOURCE: &[FormBodyFieldRole] = &[
    Revision,
    Layout,
    Module,
    Attributes,
    Parameters,
    Commands,
    NavigationPanel,
];
const NATIVE: &[FormBodyFieldRole] = &[
    Revision,
    Layout,
    Module,
    Attributes,
    Parameters,
    Commands,
    NavigationPanel,
    CommandBar,
    AdoptionFlag,
    BaseForm,
];

pub struct FormBodyEnvelopeSchema {
    roles: &'static [FormBodyFieldRole],
    legacy_root_only: bool,
}

impl FormBodyEnvelopeSchema {
    /// The body parser counts fields following the revision, layout and module.
    pub fn from_tail_count(revision: &str, trailing: usize) -> Option<Self> {
        Self::from_raw(revision, trailing.checked_add(3)?)
    }

    pub fn from_raw(revision: &str, field_count: usize) -> Option<Self> {
        let roles = match (revision.trim(), field_count) {
            ("4", 7) => SOURCE,
            ("3" | "4", 10) => NATIVE,
            _ => return None,
        };
        Some(Self {
            roles,
            legacy_root_only: revision.trim() == "3",
        })
    }

    /// The compact source writer binds controls by their local identity UUID.
    pub fn allows_local_control_ids(&self) -> bool {
        self.roles == SOURCE
    }

    pub fn roles(&self) -> &'static [FormBodyFieldRole] {
        self.roles
    }

    /// The stand's revision-three envelopes contain root 49 only; root 50
    /// and the newer 59 are evidenced under revision four.
    pub fn root_kind(&self, marker: &str) -> Option<FormBodyRootKind> {
        if self.legacy_root_only && marker.trim() != "49" {
            return None;
        }
        FormBodyRootKind::from_raw(marker)
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormBodyRootKind {
    Classic,
    Modern,
}

impl FormBodyRootKind {
    pub fn from_raw(marker: &str) -> Option<Self> {
        match marker.trim() {
            "49" | "50" => Some(Self::Classic),
            crate::FormRootV85TrailerSchema::REVISION => Some(Self::Modern),
            _ => None,
        }
    }
}

/// Record spans excluding the typed section header. Attributes have a
/// separately checked sub-table/binding/storage tail after their records.
pub fn form_body_section_records(role: FormBodyFieldRole, fields: &[&str]) -> Option<Range<usize>> {
    if matches!(role, Attributes | NavigationPanel) && fields == ["0"] {
        return Some(1..1);
    }
    let (marker, rest) = fields.split_first()?;
    let (count, records) = rest.split_first()?;
    let count = count.trim().parse::<usize>().ok()?;
    let start = fields.len() - records.len();
    match role {
        Attributes if marker.trim() == "4" && count <= records.len() => {
            Some(start..start.checked_add(count)?)
        }
        Parameters | Commands | NavigationPanel | CommandBar
            if marker.trim() == "0" && count == records.len() =>
        {
            Some(start..fields.len())
        }
        _ => None,
    }
}

/// The export reader can project known prefixes. First publication stores
/// every byte, so the full member and its qualifiers must be representable.
pub fn initial_type_member(parts: &[&str]) -> bool {
    let flag = |s: &str| matches!(s.trim(), "0" | "1");
    match parts {
        [kind] => matches!(
            kind.trim(),
            r#""B""# | r#""D""# | r#""S""# | r#""R""# | r#""L""# | r#""N""#
        ),
        [kind, part] if kind.trim() == r#""D""# => matches!(part.trim(), r#""D""# | r#""T""#),
        [kind, reference] if kind.trim() == r##""#""## => {
            uuid::Uuid::parse_str(reference.trim()).is_ok()
        }
        [kind, length, fixed] if matches!(kind.trim(), r#""S""# | r#""R""#) => {
            length.trim().parse::<u32>().is_ok() && flag(fixed)
        }
        [kind, digits, scale, sign] if kind.trim() == r#""N""# => {
            matches!((digits.trim().parse::<u32>(), scale.trim().parse::<u32>()),
                (Ok(n), Ok(s)) if s <= n)
                && flag(sign)
        }
        _ => false,
    }
}

/// Complete parameter record emitted by format_form_body_new_parameter.
pub fn initial_form_parameter<'a>(fields: &[&'a str]) -> Option<(&'a str, &'a str)> {
    let [marker, name, pattern, key] = fields else {
        return None;
    };
    (marker.trim() == "0" && matches!(key.trim(), "0" | "1")).then_some((name, pattern))
}

/// Revision 9 has a variable column block between the fixed header and
/// the settings/functional-options pair. See format_form_body_new_attribute
/// and the populated column records in the form attribute reader tests.
pub struct InitialFormAttribute<'a> {
    pub identity: &'a str,
    pub name: &'a str,
    pub title: &'a str,
    pub pattern: &'a str,
    pub rights: [&'a str; 2],
    pub paths: [&'a str; 2],
    pub settings: &'a str,
    pub options: &'a str,
    pub columns: &'a [&'a str],
}
impl<'a> InitialFormAttribute<'a> {
    pub const fn settings_slot(column_count: usize) -> usize {
        14 + column_count
    }

    pub fn from_raw(fields: &'a [&'a str]) -> Option<Self> {
        let [
            marker,
            identity,
            reserved,
            name,
            title,
            pattern,
            view,
            edit,
            usage,
            save,
            main,
            saved,
            check,
            count,
            columns @ ..,
            settings,
            options,
        ] = fields
        else {
            return None;
        };
        if marker.trim() != "9"
            || reserved.trim() != "0"
            || ![main, saved, check]
                .iter()
                .all(|v| matches!(v.trim(), "0" | "1"))
            || count.trim().parse::<usize>().ok()? != columns.len()
        {
            return None;
        }
        Some(Self {
            identity,
            name,
            title,
            pattern,
            rights: [view, edit],
            paths: [usage, save],
            settings,
            options,
            columns,
        })
    }
}

/// Both UseAlways and Save use the path lists emitted by format_form_attribute_save.
pub fn initial_attribute_entries<'a>(values: &'a [&'a str]) -> Option<&'a [&'a str]> {
    let [revision, count, entries @ ..] = values else {
        return None;
    };
    (revision.trim() == "0" && count.trim().parse::<usize>().ok()? == entries.len())
        .then_some(entries)
}

pub fn initial_attribute_path<'a>(path: &'a [&'a str]) -> Option<&'a [&'a str]> {
    let (count, components) = path.split_first()?;
    (count.trim().parse::<usize>().ok()? == components.len()).then_some(components)
}

/// Attribute settings are key/value pairs, not one member per item.
pub fn initial_attribute_settings<'a>(values: &'a [&'a str]) -> Option<&'a [&'a str]> {
    let [revision, count, entries @ ..] = values else {
        return None;
    };
    (revision.trim() == "0" && count.trim().parse::<usize>().ok()?.checked_mul(2)? == entries.len())
        .then_some(entries)
}

/// Member roles of format_form_attribute_column, shared by all column-bearing attributes.
pub struct InitialFormColumn<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub title: &'a str,
    pub pattern: &'a str,
    pub rights: [&'a str; 2],
    pub options: &'a str,
}
impl<'a> InitialFormColumn<'a> {
    pub fn from_raw(fields: &[&'a str]) -> Option<Self> {
        crate::FormAttributeColumnSchema::from_raw_layout(fields)?;
        let [
            _,
            id,
            reserved,
            name,
            title,
            pattern,
            view,
            edit,
            options,
            check,
        ] = fields
        else {
            return None;
        };
        (reserved.trim() == "0" && matches!(check.trim(), "0" | "1")).then_some(Self {
            id,
            name,
            title,
            pattern,
            rights: [view, edit],
            options,
        })
    }
}

/// Initial configurations are not extensions or adopted forms.
pub fn form_body_initial_footer(role: FormBodyFieldRole, value: &str) -> bool {
    matches!(role, AdoptionFlag | BaseForm) && value.trim() == "0"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_and_native_envelopes_have_explicit_roles() {
        assert_eq!(
            FormBodyEnvelopeSchema::from_raw("4", 7).unwrap().roles(),
            SOURCE
        );
        assert_eq!(
            FormBodyEnvelopeSchema::from_raw("3", 10).unwrap().roles(),
            NATIVE
        );
        for count in [0, 3, 6, 8, 9, 11] {
            assert!(FormBodyEnvelopeSchema::from_raw("4", count).is_none());
        }
        assert!(FormBodyEnvelopeSchema::from_raw("3", 7).is_none());
        assert!(FormBodyEnvelopeSchema::from_raw("999", 10).is_none());
        let legacy = FormBodyEnvelopeSchema::from_raw("3", 10).unwrap();
        assert_eq!(legacy.root_kind("49"), Some(FormBodyRootKind::Classic));
        assert!(legacy.root_kind("50").is_none());
        assert!(legacy.root_kind("59").is_none());
    }

    #[test]
    fn counted_sections_refuse_unknown_markers_and_unbound_members() {
        assert_eq!(
            form_body_section_records(Commands, &["0", "1", "{}"]),
            Some(2..3)
        );
        for fields in [
            &["0", "2", "{}"][..],
            &["0", "0", "{}"][..],
            &["9", "0"][..],
        ] {
            assert!(form_body_section_records(Commands, fields).is_none());
        }
        assert_eq!(
            form_body_section_records(Attributes, &["4", "0", "0", "0", "0"]),
            Some(2..2)
        );
    }
}
