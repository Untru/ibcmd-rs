//! Tabular section envelope roles and its decimal line-number precision.

use anyhow::{Context, Result, ensure};

use super::{TsWrapper, Versioned};
use crate::brace::Brace;

/// Native 8.3.27 added the stored precision, ranging from five through nine.
/// Older envelopes mean five. The platform documents the same domain:
/// https://wonderland.v8.1c.ru/blog/uvelichenie-kolichestva-zapisey-v-tablichnykh-chastyakh/
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineNumberLength(u32);

impl LineNumberLength {
    pub const LEGACY: Self = Self(5);

    pub fn new(digits: u64) -> Result<Self> {
        ensure!(
            (5..=9).contains(&digits),
            "invalid tabular line-number length"
        );
        Ok(Self(digits as u32))
    }

    pub const fn digits(self) -> u32 {
        self.0
    }

    pub fn max_rows(self) -> u32 {
        // The private constructor bounds the exponent, so this fits u32.
        10u32.pow(self.0) - 1
    }
}

impl TsWrapper {
    const VERSION_SLOT: usize = 0;
    const RECORD_SLOT: usize = 1;
    const FIRST_PROPERTY_SLOT: usize = 2;
    const SECOND_PROPERTY_SLOT: usize = 3;

    fn signature(self) -> (i64, usize) {
        match self {
            Self::Bare(version) => (version, 2),
            Self::Use(version) | Self::Length(version) => (version, 3),
            Self::UseAndLength(version) => (version, 4),
        }
    }

    fn matches(self, fields: &[Brace]) -> bool {
        let (version, count) = self.signature();
        fields.len() == count
            && fields
                .get(Self::VERSION_SLOT)
                .and_then(Brace::as_atom)
                .and_then(|value| value.parse::<i64>().ok())
                == Some(version)
            && fields
                .get(Self::RECORD_SLOT)
                .and_then(Brace::as_list)
                .is_some()
    }

    pub fn usage_value(self, fields: &[Brace]) -> Result<Option<&Brace>> {
        ensure!(self.matches(fields), "unknown tabular section envelope");
        Ok(match self {
            Self::Use(_) | Self::UseAndLength(_) => fields.get(Self::FIRST_PROPERTY_SLOT),
            _ => None,
        })
    }

    pub fn line_number_length(self, fields: &[Brace]) -> Result<LineNumberLength> {
        ensure!(self.matches(fields), "unknown tabular section envelope");
        let slot = match self {
            Self::Bare(_) | Self::Use(_) => return Ok(LineNumberLength::LEGACY),
            Self::Length(_) => Self::FIRST_PROPERTY_SLOT,
            Self::UseAndLength(_) => Self::SECOND_PROPERTY_SLOT,
        };
        let digits = fields
            .get(slot)
            .and_then(Brace::as_atom)
            .and_then(|value| value.parse::<u64>().ok())
            .context("tabular section has no numeric line-number length")?;
        LineNumberLength::new(digits)
    }

    /// Raw stored line-number length for XML export, accepting `0` for
    /// adopted extension tabular sections whose uncontrolled length is omitted.
    pub fn raw_line_number_length(self, fields: &[Brace]) -> Result<u32> {
        ensure!(self.matches(fields), "unknown tabular section envelope");
        let slot = match self {
            Self::Bare(_) | Self::Use(_) => return Ok(LineNumberLength::LEGACY.digits()),
            Self::Length(_) => Self::FIRST_PROPERTY_SLOT,
            Self::UseAndLength(_) => Self::SECOND_PROPERTY_SLOT,
        };
        let digits = fields
            .get(slot)
            .and_then(Brace::as_atom)
            .and_then(|value| value.parse::<u64>().ok())
            .context("tabular section has no numeric line-number length")?;
        if digits == 0 {
            return Ok(0);
        }
        Ok(LineNumberLength::new(digits)?.digits())
    }
}

impl Versioned<TsWrapper> {
    /// Select one declared envelope by version and roles; an invalid modern
    /// precision never retries an older parser or acquires its default.
    pub fn line_number_length(self, fields: &[Brace]) -> Result<LineNumberLength> {
        let selected = match (self.old.matches(fields), self.modern.matches(fields)) {
            (true, false) => self.old,
            (false, true) => self.modern,
            (true, true) if self.old == self.modern => self.old,
            _ => anyhow::bail!("unknown or ambiguous tabular section envelope"),
        };
        selected.line_number_length(fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_declared_envelope_exposes_its_own_optional_roles() {
        for (wrapper, fields, has_usage, digits) in [
            (
                TsWrapper::Bare(1),
                vec![Brace::num(1), Brace::List(vec![])],
                false,
                5,
            ),
            (
                TsWrapper::Use(1),
                vec![Brace::num(1), Brace::List(vec![]), Brace::num(2)],
                true,
                5,
            ),
            (
                TsWrapper::Length(2),
                vec![Brace::num(2), Brace::List(vec![]), Brace::num(8)],
                false,
                8,
            ),
            (
                TsWrapper::UseAndLength(2),
                vec![
                    Brace::num(2),
                    Brace::List(vec![]),
                    Brace::num(2),
                    Brace::num(9),
                ],
                true,
                9,
            ),
        ] {
            assert_eq!(wrapper.usage_value(&fields).unwrap().is_some(), has_usage);
            assert_eq!(
                wrapper.line_number_length(&fields).unwrap().digits(),
                digits
            );
            let mut with_extra_role = fields.clone();
            with_extra_role.push(Brace::num(0));
            assert!(wrapper.line_number_length(&with_extra_role).is_err());
        }
    }

    #[test]
    fn explicit_precision_and_legacy_default_have_distinct_complete_envelopes() {
        let schema = Versioned {
            old: TsWrapper::Use(1),
            modern: TsWrapper::UseAndLength(2),
        };
        let legacy = vec![Brace::num(1), Brace::List(vec![]), Brace::num(0)];
        assert_eq!(
            schema.line_number_length(&legacy).unwrap(),
            LineNumberLength::LEGACY
        );
        for digits in 5..=9 {
            let fields = vec![
                Brace::num(2),
                Brace::List(vec![]),
                Brace::num(0),
                Brace::num(digits),
            ];
            let length = schema.line_number_length(&fields).unwrap();
            assert_eq!(length.digits(), digits as u32);
            assert_eq!(length.max_rows(), 10u32.pow(digits as u32) - 1);
        }
        for value in ["-1", "0", "4", "10", "18446744073709551616", "{9}"] {
            let fields = vec![
                Brace::num(2),
                Brace::List(vec![]),
                Brace::num(0),
                Brace::atom(value),
            ];
            assert!(schema.line_number_length(&fields).is_err());
        }
        assert!(schema.line_number_length(&legacy[..2]).is_err());
        assert!(TsWrapper::Length(2).line_number_length(&legacy).is_err());
        assert!(LineNumberLength::new(u64::MAX).is_err());
    }
}
