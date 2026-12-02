//! Kind names the dump pipeline routes on by name.
//!
//! The guarded physical-adapter slice must not repeat a family name in a
//! routing decision, so the facts live here: a caller compares against a
//! schema predicate instead of spelling the literal again.

/// The configuration's own common-template family (`CommonTemplates/`).
pub const COMMON_TEMPLATE_KIND: &str = "CommonTemplate";
pub const COMMON_PICTURE_KIND: &str = "CommonPicture";
pub const COMMON_FORM_KIND: &str = "CommonForm";
pub const CATALOG_KIND: &str = "Catalog";
pub const DOCUMENT_KIND: &str = "Document";
pub const ENUM_KIND: &str = "Enum";
pub const LANGUAGE_KIND: &str = "Language";
pub const COMMON_MODULE_KIND: &str = "CommonModule";
pub const SUBSYSTEM_KIND: &str = "Subsystem";
pub const SUBSYSTEM_OWNER_SEPARATOR: &str = ".Subsystem.";

/// Whether a row's kind is the configuration's own common-template family.
#[must_use]
pub const fn is_common_template_kind(kind: &str) -> bool {
    matches!(kind.as_bytes(), b"CommonTemplate")
}
