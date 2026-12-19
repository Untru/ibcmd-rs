//! Versioned wire layout of the shared `Picture` value/record.
//!
//! `Picture` is used by several metadata classes (`CommonCommand`,
//! `CommandGroup`, `Bot`, ...). Its reader accepts both historical wire
//! revisions and its writer emits the current one; classes owning a picture
//! refer to this codec rather than to picture revision numbers.
//!
//! Wire layout (`{tag, present, source, script, x, y, loadTransparent, ...}`):
//! - revision `3`: 8 members, no trailing script string;
//! - revision `4` (current): 9 members, appends an empty string.
//!
//! A present picture stores its source in member 2: `{0, <uuid>}` for a
//! platform/common picture or `{<negative code>}` for a standard picture by
//! code. `present = 0` means an empty picture.

/// Current `Picture` wire revision written by the canonical writer.
pub const CURRENT_REVISION_TAG: &str = "4";

/// Historical `Picture` wire revisions accepted by the reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureRevision {
    pub tag: &'static str,
    pub members: usize,
}

pub const REVISIONS: &[PictureRevision] = &[
    PictureRevision {
        tag: "3",
        members: 8,
    },
    PictureRevision {
        tag: "4",
        members: 9,
    },
];

pub fn revision(tag: &str) -> Option<&'static PictureRevision> {
    REVISIONS.iter().find(|revision| revision.tag == tag)
}

pub fn supports(tag: &str, members: usize) -> bool {
    revision(tag).is_some_and(|revision| revision.members == members)
}
