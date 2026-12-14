//! Initial relations of channel-free integration services and bot queues.
//! Complete layouts measured on generated 27/85 Coverage in both locales.

pub use crate::metadata_kind::{BOT_KIND, INTEGRATION_SERVICE_KIND};
pub const ADDRESS: &str = "ExternalIntegrationServiceAddress";

/// Stored field: name, database tag, length, precision, nullable.
pub type Field = (&'static str, &'static str, u64, u64, bool);
/// Stored index: name, unique, clustered, ordered key components.
pub type Index = (&'static str, bool, bool, &'static [&'static str]);

pub struct Relation {
    pub kind: &'static str,
    pub fields: &'static [Field],
    pub indexes: &'static [Index],
}

// Native allocation/schema order within each service owner. These are
// ordinary numbered system relations, not global shared singleton rows.
pub const INTEGRATION: [Relation; 3] = [
    Relation {
        kind: "IntegServiceSettings",
        fields: &[
            ("Active", "L", 0, 0, false),
            ("Content", "B", 0x8000_0000, 0, true),
        ],
        indexes: &[],
    },
    Relation {
        kind: "IntegServiceMsgBody",
        fields: &[
            ("MessageBodyId", "B", 16, 0, false),
            ("MessageBodyPartPosition", "N", 10, 0, false),
            ("MessageBodyPart", "B", 0x8000_0000, 0, false),
            ("ExpirationDate", "T", 0, 0, false),
        ],
        indexes: &[
            (
                "MessageBodyIdMessageBodyPartPosition",
                true,
                true,
                &["MessageBodyId", "MessageBodyPartPosition"],
            ),
            ("ExpirationDate", false, false, &["ExpirationDate"]),
        ],
    },
    Relation {
        kind: "IntegServiceExtMsgBody",
        fields: &[
            ("MessageBodyKey", "S", 0x8000_0200, 0, false),
            ("ExpirationDate", "T", 0, 0, false),
        ],
        indexes: &[
            ("MessageBodyKey", true, true, &["MessageBodyKey"]),
            ("ExpirationDate", false, false, &["ExpirationDate"]),
        ],
    },
];

/// Both predefined and non-predefined bots start with an empty incoming queue.
pub const BOT_QUEUE: Relation = Relation {
    kind: "EcsBotInQueue",
    fields: &[
        ("MessageId", "B", 16, 0, false),
        ("Position", "N", 10, 0, false),
        ("RecipientCode", "S", 0x8000_0100, 0, false),
        ("ExpirationDate", "T", 0, 0, false),
        ("Processed", "L", 0, 0, false),
        ("MessageHeader", "B", 0x8000_0000, 0, true),
        ("MessageBody", "B", 0x8000_0000, 0, true),
    ],
    indexes: &[
        ("MessageId", true, true, &["RecipientCode", "MessageId"]),
        (
            "Position",
            true,
            false,
            &["RecipientCode", "Processed", "Position"],
        ),
    ],
};
