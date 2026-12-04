//! Populated typed S1 transition with a retained original MVCC generation.
mod copy;
mod finalization;
mod index_types;
pub(super) mod layout;
mod namespace;
mod prepared;
mod restore;
mod rows;

pub(super) use finalization::FinalizationImage;
pub(super) use prepared::{
    Postimage, Prepared, Recovery, read_postimage, require_reference_absence,
    require_reference_originals,
};
pub(super) fn catalog_lockset() -> Vec<&'static str> {
    namespace::catalogs()
}

pub(super) use namespace::require_resolved_generation;
