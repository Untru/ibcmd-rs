//! Kind names the dump pipeline routes on by name.
//!
//! The guarded physical-adapter slice must not repeat a family name in a
//! routing decision, so the facts live here: a caller compares against a
//! schema predicate instead of spelling the literal again.

/// The configuration's own common-template family (`CommonTemplates/`).
pub const COMMON_TEMPLATE_KIND: &str = "CommonTemplate";
pub const COMMON_PICTURE_KIND: &str = "CommonPicture";
pub const CATALOG_KIND: &str = "Catalog";
pub const DOCUMENT_KIND: &str = "Document";
pub const ROLE_KIND: &str = "Role";
pub const ENUM_KIND: &str = "Enum";
pub const ENUM_VALUE_KIND: &str = "EnumValue";
pub const LANGUAGE_KIND: &str = "Language";
pub const COMMON_MODULE_KIND: &str = "CommonModule";
pub const DEFINED_TYPE_KIND: &str = "DefinedType";
pub const CONSTANT_KIND: &str = "Constant";
pub const CONSTANT_CLASS: &str = "0195e80c-b157-11d4-9435-004095e12fc7";
pub const FUNCTIONAL_OPTION_KIND: &str = "FunctionalOption";

/// Measured descriptor-only static root families. This classification is
/// not itself initial publication admission: the planner still proves the
/// complete descriptor and its reference graph and profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticRegistryKind {
    DocumentNumerator,
    FunctionalOptionsParameter,
    Interface,
    StyleItem,
    PaletteColor,
}
impl StaticRegistryKind {
    #[must_use]
    pub const fn from_kind(kind: &str) -> Option<Self> {
        Some(match kind.as_bytes() {
            b"DocumentNumerator" => Self::DocumentNumerator,
            b"FunctionalOptionsParameter" => Self::FunctionalOptionsParameter,
            b"Interface" => Self::Interface,
            b"StyleItem" => Self::StyleItem,
            b"PaletteColor" => Self::PaletteColor,
            _ => return None,
        })
    }
}

/// Whether a row's kind is the configuration's own common-template family.
#[must_use]
pub const fn is_common_template_kind(kind: &str) -> bool {
    matches!(kind.as_bytes(), b"CommonTemplate")
}
/// The tabular-section declaration used by metadata data paths.
pub const TABULAR_SECTION_KIND: &str = "TabularSection";

/// An extension-binding property of a metadata descriptor.
#[derive(Clone, Copy)]
pub enum MetadataAdoptionProperty {
    Belonging,
    ExtendedObject,
}

impl MetadataAdoptionProperty {
    pub fn from_xml_path(path: &[String]) -> Option<Self> {
        let [root, _, properties, field] = path else {
            return None;
        };
        if root != "MetaDataObject" || properties != "Properties" {
            return None;
        }
        Self::from_xml_field(field)
    }

    pub fn from_section_xml_path(path: &[String]) -> Option<Self> {
        let [root, _, children, section, properties, field] = path else {
            return None;
        };
        if root != "MetaDataObject"
            || children != "ChildObjects"
            || section != TABULAR_SECTION_KIND
            || properties != "Properties"
        {
            return None;
        }
        Self::from_xml_field(field)
    }

    fn from_xml_field(field: &str) -> Option<Self> {
        match field {
            "ObjectBelonging" => Some(Self::Belonging),
            "ExtendedConfigurationObject" => Some(Self::ExtendedObject),
            _ => None,
        }
    }

    pub fn is_adopted(value: &str) -> bool {
        value == "Adopted"
    }
}
