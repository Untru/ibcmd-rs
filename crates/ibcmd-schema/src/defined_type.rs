//! DefinedType payload coordinates shared by descriptor decoding and indexing.
//! Native 8.3.27.2214 and 8.5.1.1150 corpus-defined-type-resource records use
//! `{0,<type id>,<value id>,<metadata header>,<type pattern>}`.

pub struct DefinedTypeLayout;

impl DefinedTypeLayout {
    pub const KIND: &'static str = "DefinedType";
    /// The generated-type category in a DefinedType's descriptor.
    pub const GENERATED_CATEGORY: &'static str = "DefinedType";
    /// XML type member denoting a string primitive.
    pub const STRING_MEMBER_TYPE: &'static str = "xs:string";
    pub const REVISION: &'static str = "0";
    pub const TYPE_ID: usize = 1;
    pub const VALUE_ID: usize = 2;
    pub const HEADER: usize = 3;
    pub const PATTERN: usize = 4;
}
