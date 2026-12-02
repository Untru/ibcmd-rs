//! Native initial command-group service cache vocabulary, measured on
//! 8.3.27.2214 and 8.5.1.1529, including picture and localized controls.
//! These are cache property identifiers, not descriptor positional slots.

pub const COMMAND_GROUP_KIND: &str = "CommandGroup";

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
pub const REPRESENTATION: TypedProperty = TypedProperty {
    id: "17",
    class: "2338bb67-ff6b-45a0-be57-3f002f7cbfa4",
};
