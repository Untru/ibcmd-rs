//! Incoming-message relations owned by Bot metadata descriptors.
//! Measured on 8.3.27.2214 and 8.5.1.1529, for both predefined values.

pub const KIND: &str = "Bot";
pub const TABLE_KIND: &str = "EcsBotInQueue";

/// Name, database tag, length, precision, nullable.
pub const FIELDS: &[(&str, &str, u64, u64, bool)] = &[
    ("MessageId", "B", 16, 0, false),
    ("Position", "N", 10, 0, false),
    ("RecipientCode", "S", 0x8000_0100, 0, false),
    ("ExpirationDate", "T", 0, 0, false),
    ("Processed", "L", 0, 0, false),
    ("MessageHeader", "B", 0x8000_0000, 0, true),
    ("MessageBody", "B", 0x8000_0000, 0, true),
];

/// Native indexes: name, clustered, key components. Both are unique.
pub const INDEXES: &[(&str, bool, &[&str])] = &[
    ("MessageId", true, &["RecipientCode", "MessageId"]),
    (
        "Position",
        false,
        &["RecipientCode", "Processed", "Position"],
    ),
];
