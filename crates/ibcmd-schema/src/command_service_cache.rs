//! Native initial command-group service cache vocabulary, measured on
//! 8.3.27.2214 and 8.5.1.1529, including picture and localized controls.
//! These are cache property identifiers, not descriptor positional slots.

pub const COMMAND_GROUP_KIND: &str = "CommandGroup";
pub const COMMON_COMMAND_KIND: &str = "CommonCommand";
/// The inline command of an owning metadata object.
pub const OWNED_COMMAND_KIND: &str = "Command";
pub const COMMON_COMMAND_CLASS: &str = "078a6af8-d22c-4248-9c33-7e90075a3d2c";
/// Explicit stored UUID fallback in the descriptor XML vocabulary.
pub const EXPLICIT_UUID_REFERENCE_PREFIX: &str = "0:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypedProperty {
    pub id: &'static str,
    pub class: &'static str,
}

pub const TOOLTIP: TypedProperty = TypedProperty {
    id: "1",
    class: "87024738-fc2a-4436-ada1-df79d395c424",
};
pub const CATEGORY: TypedProperty = TypedProperty {
    id: "13",
    class: "6ab339d8-57d3-444c-ae7d-db59a10edd25",
};
pub const PICTURE: TypedProperty = TypedProperty {
    id: "14",
    class: "e6f51714-91cb-4dce-94fe-90ae3e3e1ad1",
};
/// Subsystem picture property in the shared help-properties map.
pub const SUBSYSTEM_PICTURE: TypedProperty = TypedProperty {
    id: "12",
    class: PICTURE.class,
};
pub const REPRESENTATION: TypedProperty = TypedProperty {
    id: "17",
    class: "2338bb67-ff6b-45a0-be57-3f002f7cbfa4",
};

pub const COMMAND_IDENTITY: TypedProperty = TypedProperty {
    id: "0",
    class: "3f1668bb-0138-4e30-bfd7-f2112c568774",
};
pub const COMMAND_SHORTCUT: TypedProperty = TypedProperty {
    id: "2",
    class: "69cf4251-8759-11d5-bf7e-0050bae2bc79",
};
pub const COMMAND_PICTURE: TypedProperty = TypedProperty {
    id: "3",
    class: PICTURE.class,
};
pub const COMMAND_REPRESENTATION_ID: &str = "4";
pub const COMMAND_PARAMETER_TYPE: TypedProperty = TypedProperty {
    id: "5",
    class: "f5c65050-3bbb-11d5-b988-0050bae0a95d",
};
pub const COMMAND_PARAMETER_USE_ID: &str = "6";
pub const COMMAND_MODIFIES_DATA_ID: &str = "7";
pub const COMMAND_GROUP: TypedProperty = TypedProperty {
    id: "8",
    class: "63dda45f-7afe-460a-8044-603c19866864",
};

pub const DEFAULT_REPRESENTATION: i64 = 3;
pub const DEFAULT_PARAMETER_USE_MODE: i64 = 0;
