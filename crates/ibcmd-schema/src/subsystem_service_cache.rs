//! Native initial subsystem service cache vocabulary, measured on
//! 8.3.27.2214 and 8.5.1.1529, including picture property identity,
//! content/one-command cache envelope, and explanation section binding.
//! These are cache property identifiers, not descriptor positional slots.

use crate::command_service_cache::{self, TypedProperty};

pub const SUBSYSTEM_KIND: &str = "Subsystem";
pub const SUBSYSTEM_CLASS: &str = "37f2fa9a-b276-11d4-9435-004095e12fc7";
pub const SUBSYSTEM_PICTURE: TypedProperty = TypedProperty {
    id: "12",
    class: command_service_cache::PICTURE.class,
};
pub const SUBSYSTEM_CONTENT_CACHE_VERSION: i64 = 1;
pub const SUBSYSTEM_EXPLANATION_PROPERTY: &str = "Explanation";
pub const SUBSYSTEM_MAX_NESTING_DEPTH: usize = 128;
