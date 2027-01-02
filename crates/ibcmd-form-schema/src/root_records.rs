//! Required root record roles and serialized variant envelopes. Key meanings
//! follow native_root_property_bag and the existing root property readers;
//! known report-private strings/flags retain their typed serialized values.
use crate::form_root_trailer_optional_blocks;
use std::ops::Range;

/// Optional object-action defaults in a form root's counted property bag.
/// Native XML import on 8.3.27.2214 and 8.5.1.1529 materializes these three
/// entries for a declared CatalogObject main attribute only when the form
/// contains an explicit event or control command link. A module, an empty
/// event collection or an unlinked command declaration alone does not do so.
/// The direct AutoFillCheck field is independent; these entries must not
/// replace it. Other object classes and adopted forms have separate layouts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormRootObjectActionDefaults {
    Omitted,
    Materialized,
}

impl FormRootObjectActionDefaults {
    pub fn for_catalog_family(declared_main_type: &str, has_action_link: bool) -> Self {
        if declared_main_type == "cfg:CatalogObject" && !has_action_link {
            Self::Omitted
        } else {
            Self::Materialized
        }
    }

    pub const fn entries(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Omitted => &[],
            Self::Materialized => &[("24", "{\"B\",0}"), ("25", "{\"U\"}"), ("26", "{\"B\",1}")],
        }
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormRootPropertyKind {
    FoldersAndItems,
    ItemReference,
    AutoTime,
    PostingMode,
    Boolean,
    ReportValue,
    ReportAttributeReference,
    ReportFormType,
    SerializedString,
    Undefined,
    ReportVariants,
    AutoShowState,
    ReportResultViewMode,
    ViewModeApplication,
}
impl FormRootPropertyKind {
    pub fn accepts_enum_code(self, raw: &str) -> bool {
        use crate::FormRootPropertyBagSchema as Bag;
        use FormRootPropertyKind::*;
        let codes: &[(&str, &str)] = match self {
            AutoTime => &Bag::DOCUMENT_AUTO_TIME_VALUES,
            PostingMode => &Bag::DOCUMENT_POSTING_MODE_VALUES,
            ReportFormType => &Bag::REPORT_FORM_TYPE_VALUES,
            ReportResultViewMode => &Bag::REPORT_RESULT_VIEW_MODE_VALUES,
            AutoShowState => &Bag::REPORT_AUTO_SHOW_STATE_VALUES,
            ViewModeApplication => &Bag::REPORT_RESULT_APPLICATION_MODE_VALUES,
            FoldersAndItems => return matches!(raw.trim(), "0" | "1" | "2"),
            _ => return false,
        };
        codes.iter().any(|&(_, code)| code == raw.trim())
    }
    pub fn from_key(key: &str) -> Option<Self> {
        use FormRootPropertyKind::*;
        Some(match key.trim() {
            "0" => FoldersAndItems,
            "1" | "23" => ItemReference,
            "2" => AutoTime,
            "3" => PostingMode,
            "4" | "14" | "16" | "24" | "26" | "28" => Boolean,
            "5" | "6" => ReportValue,
            "20" => ReportAttributeReference,
            "7" => ReportFormType,
            "8" | "9" | "10" | "11" | "12" | "13" | "18" | "19" | "22" => SerializedString,
            "15" | "25" => Undefined,
            "17" => ReportVariants,
            "21" => AutoShowState,
            "27" => ReportResultViewMode,
            "29" => ViewModeApplication,
            _ => return None,
        })
    }
}
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormRootVariant<'a> {
    Undefined,
    Boolean(&'a str),
    Number(&'a str),
    String(&'a str),
    Reference {
        type_uuid: &'a str,
        payload: &'a str,
    },
    Nil,
}
impl<'a> FormRootVariant<'a> {
    pub fn from_fields(fields: &[&'a str]) -> Option<Self> {
        match fields {
            [mark] if mark.trim() == "\"U\"" => Some(Self::Undefined),
            [mark, value] if mark.trim() == "\"B\"" && matches!(value.trim(), "0" | "1") => {
                Some(Self::Boolean(value.trim()))
            }
            [mark, value] if mark.trim() == "\"N\"" && Self::number_is_valid(value.trim()) => {
                Some(Self::Number(value.trim()))
            }
            [mark, value] if mark.trim() == "\"S\"" => Some(Self::String(value.trim())),
            [mark, id, payload]
                if mark.trim() == "\"#\""
                    && uuid::Uuid::parse_str(id.trim()).is_ok_and(|id| !id.is_nil()) =>
            {
                Some(Self::Reference {
                    type_uuid: id.trim(),
                    payload: payload.trim(),
                })
            }
            [mark, id, value]
                if mark.trim() == "\"\""
                    && uuid::Uuid::parse_str(id.trim()).is_ok_and(|id| id.is_nil())
                    && value.trim() == "0" =>
            {
                Some(Self::Nil)
            }
            _ => None,
        }
    }
    pub fn number_is_valid(raw: &str) -> bool {
        let raw = raw.strip_prefix('-').unwrap_or(raw);
        let mut parts = raw.split('.');
        let integral = parts.next().unwrap_or_default();
        if integral.is_empty() || !integral.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if let Some(decimal) = parts.next()
            && (decimal.is_empty() || !decimal.bytes().all(|b| b.is_ascii_digit()))
        {
            return false;
        }
        parts.next().is_none()
    }
    pub fn source_empty_title(fields: &[&str]) -> bool {
        matches!(fields,[mark] if mark.trim()=="0")
    }
    /// The report value reference is either a null {0,""} or the same
    /// counted single-attribute reference the native writer constructs.
    pub fn report_reference(fields: &[&'a str]) -> Option<Option<&'a str>> {
        match fields {
            [state, end] if state.trim() == "0" && end.trim() == "\"\"" => Some(None),
            [state, identity, end] if state.trim() == "1" && end.trim() == "\"\"" => {
                Some(Some(identity.trim()))
            }
            _ => None,
        }
    }
}
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum FormRootTrailerRole {
    Quoted,
    Number,
    Navigator,
    MobileContent,
}
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FormRootTrailerRecords {
    navigators: Range<usize>,
    content: usize,
    members: Vec<(usize, FormRootTrailerRole)>,
}
impl FormRootTrailerRecords {
    const OPTIONAL_START: usize = 3;
    const QUOTED_AFTER_BLOCKS: usize = 4;
    pub fn from_raw_layout(revision: Option<&str>, trailer: &[&str]) -> Option<Self> {
        use FormRootTrailerRole::*;
        let count = form_root_trailer_optional_blocks(revision, trailer)?;
        let start = Self::OPTIONAL_START;
        let end = start.checked_add(count)?;
        let content = crate::FormRootMobileDeviceCommandBarContentSchema::CONTENT_TRAILER_SLOT
            .checked_add(count)?;
        let mut members = Vec::with_capacity(trailer.len());
        for slot in 0..trailer.len() {
            let role = if slot < 2 || slot == Self::QUOTED_AFTER_BLOCKS.checked_add(count)? {
                Quoted
            } else if (start..end).contains(&slot) {
                Navigator
            } else if slot == content {
                MobileContent
            } else {
                Number
            };
            members.push((slot, role));
        }
        Some(Self {
            navigators: start..end,
            content,
            members,
        })
    }
    pub fn members(&self) -> &[(usize, FormRootTrailerRole)] {
        &self.members
    }
    pub fn navigators(&self) -> Range<usize> {
        self.navigators.clone()
    }
    pub const fn content_slot(&self) -> usize {
        self.content
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn required_variants_have_exact_arity_and_decimal_grammar() {
        for valid in ["0", "-1", "9999999999999999999999999999999999999999.125"] {
            assert!(FormRootVariant::number_is_valid(valid));
        }
        for invalid in ["", "+1", "1e2", "NaN", ".5", "1.", "0,1", "{0}"] {
            assert!(!FormRootVariant::number_is_valid(invalid));
        }
        assert_eq!(
            FormRootVariant::from_fields(&["\"U\""]),
            Some(FormRootVariant::Undefined)
        );
        assert!(FormRootVariant::from_fields(&["\"U\"", "0"]).is_none());
        assert!(FormRootVariant::from_fields(&["\"B\"", "2"]).is_none());
        assert!(
            FormRootVariant::from_fields(&["\"#\"", "00000000-0000-0000-0000-000000000000", "0"])
                .is_none()
        );
        assert!(FormRootVariant::report_reference(&["1", "{9}"]).is_none());
        assert!(FormRootPropertyKind::from_key("999").is_none());
    }
}
