//! Measured native CommonAttribute data-separation metadata property.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataSeparation {
    Separate,
    DontUse,
}

impl DataSeparation {
    pub const SLOT: usize = 5;
    pub const XML_CODES: &[(&str, i64)] = &[("Separate", 0), ("DontUse", 1)];

    pub fn from_code(code: i64) -> Option<Self> {
        match code {
            0 => Some(Self::Separate),
            1 => Some(Self::DontUse),
            _ => None,
        }
    }

    pub fn xml_name(self) -> &'static str {
        Self::XML_CODES[match self {
            Self::Separate => 0,
            Self::DontUse => 1,
        }]
        .0
    }
}
