//! Specialized separately owned Form reference fields. The positions come
//! from the existing typed register/simple descriptor writer and inverse.
//! Roles are measured in settled native HelpProps, not inferred from names.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    List,
    RegisterRecord,
    SettingsLoad,
    SettingsSave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub property: &'static str,
    pub slot: usize,
    /// `None` means no verified service role; only nil is admitted.
    pub role: Option<Role>,
    /// A measured same-identity alias is not an isolated role assignment.
    pub alias_of: Option<&'static str>,
}

const fn field(property: &'static str, slot: usize, role: Option<Role>) -> Field {
    Field {
        property,
        slot,
        role,
        alias_of: None,
    }
}

const fn paired(property: &'static str, slot: usize, role: Role, primary: &'static str) -> Field {
    Field {
        property,
        slot,
        role: Some(role),
        alias_of: Some(primary),
    }
}

pub const JOURNAL_DEFAULT: Field = field("DefaultForm", 4, Some(Role::List));
pub const JOURNAL_AUXILIARY: Field = field("AuxiliaryForm", 13, None);
pub const INFORMATION_DEFAULT_RECORD: Field =
    field("DefaultRecordForm", 16, Some(Role::RegisterRecord));
pub const INFORMATION_DEFAULT_LIST: Field = field("DefaultListForm", 17, Some(Role::List));
pub const INFORMATION_AUXILIARY_RECORD: Field = paired(
    "AuxiliaryRecordForm",
    27,
    Role::RegisterRecord,
    INFORMATION_DEFAULT_RECORD.property,
);
pub const INFORMATION_AUXILIARY_LIST: Field = paired(
    "AuxiliaryListForm",
    28,
    Role::List,
    INFORMATION_DEFAULT_LIST.property,
);
pub const FILTER_DEFAULT: Field = field("DefaultForm", 8, Some(Role::List));
pub const FILTER_AUXILIARY: Field = field("AuxiliaryForm", 9, None);
pub const ACCUMULATION_DEFAULT_LIST: Field = field("DefaultListForm", 14, Some(Role::List));
pub const ACCUMULATION_AUXILIARY_LIST: Field = field("AuxiliaryListForm", 22, None);
pub const ACCOUNTING_DEFAULT_LIST: Field = field("DefaultListForm", 19, Some(Role::List));
pub const ACCOUNTING_AUXILIARY_LIST: Field = field("AuxiliaryListForm", 25, None);
pub const CALCULATION_DEFAULT_LIST: Field = field("DefaultListForm", 23, Some(Role::List));
pub const CALCULATION_AUXILIARY_LIST: Field = field("AuxiliaryListForm", 29, None);
pub const SETTINGS_DEFAULT_LOAD: Field = field("DefaultLoadForm", 4, Some(Role::SettingsLoad));
pub const SETTINGS_DEFAULT_SAVE: Field = field("DefaultSaveForm", 5, Some(Role::SettingsSave));
pub const SETTINGS_AUXILIARY_LOAD: Field = field("AuxiliaryLoadForm", 6, None);
pub const SETTINGS_AUXILIARY_SAVE: Field = field("AuxiliarySaveForm", 7, None);

fn fields(kind: &str) -> Option<&'static [Field]> {
    Some(match kind {
        crate::document_journal::KIND => &[JOURNAL_DEFAULT, JOURNAL_AUXILIARY],
        crate::filter_service_cache::KIND => &[FILTER_DEFAULT, FILTER_AUXILIARY],
        crate::metadata_storage_facts::INFORMATION_REGISTER_KIND => &[
            INFORMATION_DEFAULT_RECORD,
            INFORMATION_DEFAULT_LIST,
            INFORMATION_AUXILIARY_RECORD,
            INFORMATION_AUXILIARY_LIST,
        ],
        crate::accumulation_register::KIND => {
            &[ACCUMULATION_DEFAULT_LIST, ACCUMULATION_AUXILIARY_LIST]
        }
        crate::accounting_register::KIND => &[ACCOUNTING_DEFAULT_LIST, ACCOUNTING_AUXILIARY_LIST],
        crate::calculation_families::REGISTER_KIND => {
            &[CALCULATION_DEFAULT_LIST, CALCULATION_AUXILIARY_LIST]
        }
        "SettingsStorage" => &[
            SETTINGS_DEFAULT_LOAD,
            SETTINGS_DEFAULT_SAVE,
            SETTINGS_AUXILIARY_LOAD,
            SETTINGS_AUXILIARY_SAVE,
        ],
        _ => return None,
    })
}

pub fn supported(kind: &str) -> bool {
    fields(kind).is_some()
}

pub fn measured_property(kind: &str, property: &str) -> bool {
    fields(kind).is_some_and(|fields| {
        fields
            .iter()
            .any(|field| field.property == property && field.role.is_some())
    })
}

/// The checker must never classify a known but unmeasured specialty role
/// as a generic presentation change.
pub fn declared_property(kind: &str, property: &str) -> bool {
    fields(kind).is_some_and(|fields| fields.iter().any(|field| field.property == property))
}

pub struct Layout {
    pub width: usize,
    pub offset: usize,
    pub fields: &'static [Field],
}

/// Exact descriptor-owner revisions written by the existing typed codecs.
/// Accounting's period-adjustment variant owns the additional prefix slot.
pub fn layout(kind: &str, revision: &str) -> Option<Layout> {
    let (width, offset) = match (kind, revision) {
        (crate::document_journal::KIND, "26") => (17, 0),
        (crate::filter_service_cache::KIND, "14") => (13, 0),
        (crate::metadata_storage_facts::INFORMATION_REGISTER_KIND, "33") => (39, 0),
        (crate::accumulation_register::KIND, "28") => (26, 0),
        (crate::accounting_register::KIND, "21") => (30, 0),
        (crate::accounting_register::KIND, "22") => (31, 1),
        (crate::calculation_families::REGISTER_KIND, "21") => (33, 0),
        ("SettingsStorage", "2") => (8, 0),
        _ => return None,
    };
    Some(Layout {
        width,
        offset,
        fields: fields(kind)?,
    })
}
