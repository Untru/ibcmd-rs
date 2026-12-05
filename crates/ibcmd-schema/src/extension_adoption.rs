//! Native metadata-header spellings and their named adoption prefix.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderSpelling {
    Current,
    Older,
    Short,
}

impl HeaderSpelling {
    pub fn detect(version: &str, identity: &str) -> Option<Self> {
        match (version, identity) {
            ("3", "1") => Some(Self::Current),
            ("1", "0") => Some(Self::Older),
            ("2", "1") => Some(Self::Short),
            _ => None,
        }
    }

    pub fn ordinary_tail(self) -> &'static str {
        match self {
            Self::Current => "0,0,00000000-0000-0000-0000-000000000000,0",
            Self::Older => "0,0",
            Self::Short => "0,0,00000000-0000-0000-0000-000000000000",
        }
    }

    pub fn opening(self) -> &'static str {
        match self {
            Self::Current => "{3,",
            Self::Older => "{1,",
            Self::Short => "{2,",
        }
    }

    /// Number of fields in the measured ordinary metadata header.
    pub fn ordinary_fields(self) -> usize {
        ExtensionHeaderLayout::PREFIX_FIELDS
            + match self {
                Self::Current => 4,
                Self::Older => 2,
                Self::Short => 3,
            }
    }
}

pub struct ExtensionHeaderLayout;
impl ExtensionHeaderLayout {
    pub const VERSION: usize = 0;
    pub const IDENTITY: usize = 1;
    pub const NAME: usize = 2;
    pub const SYNONYM: usize = 3;
    pub const COMMENT: usize = 4;
    pub const PREFIX_FIELDS: usize = 5;
    pub const IDENTITY_FIELDS: usize = 3;
    pub const IDENTITY_VERSION: usize = 0;
    pub const IDENTITY_RESERVED: usize = 1;
    pub const IDENTITY_UUID: usize = 2;
    pub const IDENTITY_PREFIX_BYTES: usize = "{1,0,".len();
    pub const UUID_TEXT_BYTES: usize = 36;
    pub const STATE_RECORDED: u8 = 2;
    pub const STATE_EXTENDED: u8 = 3;
    pub const STATE_NOTIFY: u8 = 4;
    pub const EVENT_SUBSCRIPTION_SOURCE: &'static str = "41721fe8-6dcb-4585-9ec2-5577d430cf6b";

    pub fn header_version(value: &str) -> bool {
        matches!(value, "1" | "2" | "3")
    }

    pub fn property_state(value: u8) -> bool {
        matches!(value, Self::STATE_RECORDED | Self::STATE_EXTENDED)
    }

    /// Notify is measured for EventSubscription.Source and the extended-object
    /// property. Added-value records still use the stricter property_state.
    pub fn adoption_property_state(guid: &str, value: u8) -> bool {
        Self::property_state(value)
            || (value == Self::STATE_NOTIFY
                && (guid.eq_ignore_ascii_case(Self::EVENT_SUBSCRIPTION_SOURCE)
                    || guid.eq_ignore_ascii_case(crate::EXTENSION_EXTENDED_OBJECT_PROPERTY)))
    }
}
