//! Measured WebSocketClient storage facts (Windows 8.3.27.2214).
//! The family occupies an existing configuration section; it adds no group.

pub struct WebSocketClientLayout;

impl WebSocketClientLayout {
    pub const KIND: &'static str = "WebSocketClient";
    pub const FOLDER: &'static str = "WebSocketClients";
    pub const FAMILY_UUID: &'static str = "a7641777-7813-45c6-96ef-9d51587a6ac6";
    pub const OUTER_ARITY: usize = 3;
    pub const PAYLOAD_ARITY: usize = 11;
    pub const HEADER: usize = 1;
    pub const PREDEFINED: usize = 2;
    pub const SERVER_URL: usize = 3;
    pub const USER: usize = 4;
    pub const PASSWORD: usize = 5;
    pub const HEADERS: usize = 6;
    pub const OS_PROXY: usize = 7;
    pub const OS_AUTHENTICATION: usize = 8;
    pub const TIMEOUT: usize = 9;
    pub const AUTO_CONNECT: usize = 10;
    pub const MODULE_SUFFIX: &'static str = ".0";
    pub const MODULE_SOURCE: &'static str = "Ext/Module.bsl";

    // First publication creates predefined instances in this existing core
    // relation, identically on 8.3.27.2214 and 8.5.1.1529.
    pub const CORE_TABLE: &'static str = "WebSocketClients";
    pub const PHYSICAL_CORE_TABLE: &'static str = "_WebSocketClients";
    pub const CORE_COLUMNS: [&'static str; 8] = [
        "_ID",
        "_WSCKey",
        "_MetadataID",
        "_ServerURL",
        "_Predefined",
        "_ConnectionParameters",
        "_IBUserName",
        "_AutoConnect",
    ];
    pub const KEY_LENGTH: u32 = 100;
    pub const URL_LENGTH: u32 = 255;
    pub const USER_NAME_COLUMN: &'static str = "_IBUserName";
    pub const USER_NAME_LENGTH: u32 = 100;

    /// Typed value storage for the initial connection settings. The payload
    /// is BOM-prefixed brace text framed by markers and its byte length.
    pub const CONNECTION_TYPE_UUID: &'static str = "8705f691-03df-49e1-a063-2ac0010cfe7e";
    pub const CONNECTION_STORAGE_PREFIX: [u8; 2] = [1, 1];
    pub const CONNECTION_STORAGE_TAG: &'static str = "#";
    pub const CONNECTION_VERSION: i64 = 1;
    pub const CONNECTION_RESERVED: i64 = 0;
    pub const CONNECTION_PROXY_DEFAULTS: [i64; 5] = [3, 0, 0, 1, 0];
    pub const MAP_STRING_TAG: &'static str = "S";

    pub const fn identity() -> (&'static str, &'static str) {
        (Self::KIND, Self::FOLDER)
    }

    /// Native 8.3.27.2214 and 8.5.1.1529 first publication reserves the global
    /// Consts DBNames name for a nonempty WebSocketClient collection, even
    /// when every owner is nonpredefined and no new physical row is created.
    /// A root with no such owners does not acquire this reservation here.
    pub const fn reserves_initial_constants_group(owner_count: usize) -> bool {
        owner_count != 0
    }

    /// A discriminator, not validation: malformed flags/counts must still be
    /// diagnosed as this family rather than an IntegrationService or Form.
    /// IntegrationService carries UUIDs in these positions, not three strings.
    pub fn recognizes_fields(fields: &[&str]) -> bool {
        fields.len() > Self::PASSWORD
            && fields.first().is_some_and(|field| field.trim() == "0")
            && [Self::SERVER_URL, Self::USER, Self::PASSWORD]
                .iter()
                .all(|index| fields[*index].trim().starts_with('"'))
    }

    pub fn headers_arity(count: usize) -> Option<usize> {
        count.checked_mul(2)?.checked_add(1)
    }
}
