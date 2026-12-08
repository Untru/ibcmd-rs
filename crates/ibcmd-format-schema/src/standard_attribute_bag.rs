//! Single source of truth for StandardAttribute property-bag key UUIDs,
//! typed-wrapper class UUIDs, and Designer metadata XML root namespaces.
//!
//! Replaces 3x copy-pasted property-bag UUIDs across `ibcmd-metadata-model`'s
//! `objects_parts.rs`, `registers_parts.rs`, and `export_values.rs`.

pub const KEY_LINK_BY_TYPE: &str = "1183c14f-f814-49c6-9233-a3c26b3f64cf";
pub const KEY_FILL_CHECKING: &str = "2723eb98-b4c1-498a-a6f3-70444757902f";
pub const KEY_MULTI_LINE: &str = "2bbba66b-fabf-4863-8ba3-54b3c64c896e";
pub const KEY_FILL_FROM_FILLING_VALUE: &str = "2c8143d5-4248-4c43-8bfb-307c0be2e415";
pub const KEY_CREATE_ON_INPUT: &str = "33c74a4d-561f-4bc0-9eaa-8d21c893c0a9";
pub const KEY_TYPE_REDUCTION_MODE: &str = "3b10624f-1e3d-495d-8093-25225efc5313";
pub const KEY_MAX_VALUE: &str = "3eaf5a8b-06d6-47b0-ac7d-a9698247f499";
pub const KEY_TOOL_TIP: &str = "4690ff70-e3fa-4914-9127-6a9acc5fc949";
pub const KEY_EXTENDED_EDIT: &str = "4de03908-56f4-4396-a61e-17253afca9ac";
pub const KEY_FORMAT: &str = "580c29e2-8af4-4258-882a-7cf8073e61c8";
pub const KEY_CHOICE_FORM: &str = "6c4f7074-e7d4-48eb-b31b-132873666262";
pub const KEY_QUICK_CHOICE: &str = "6e3a1131-37a3-4da5-8895-572d9d0c9db6";
pub const KEY_CHOICE_HISTORY_ON_INPUT: &str = "7ba608f2-e654-42a3-8885-334fe88ca910";
pub const KEY_EDIT_FORMAT: &str = "88149a78-9448-4767-867b-0e650d165d2e";
pub const KEY_PASSWORD_MODE: &str = "90ae4b5d-e0fd-49ef-a008-d67c1e75038c";
pub const KEY_DATA_HISTORY: &str = "9288a8ed-b259-46d0-a8e3-70d87956ff2d";
pub const KEY_MARK_NEGATIVES: &str = "b02800e9-a8d1-42ab-9a12-f673e92be968";
pub const KEY_MIN_VALUE: &str = "c65a541f-0b91-4f33-bc88-fbaaa57f9992";
pub const KEY_SYNONYM: &str = "cf4abea3-37b2-11d4-940f-008048da11f9";
pub const KEY_COMMENT: &str = "cf4abea4-37b2-11d4-940f-008048da11f9";
pub const KEY_FULL_TEXT_SEARCH: &str = "d4232326-022b-421e-b6d3-88e418f74327";
pub const KEY_CHOICE_PARAMETER_LINKS: &str = "e3da683b-c54a-457a-a243-b9b4f9bf76dd";
pub const KEY_FILL_VALUE: &str = "e6b3f5f3-bdf3-4ad0-bc60-7323b3feb208";
pub const KEY_MASK: &str = "f49e4ced-4033-4e6c-8755-9fbaaccd6078";
pub const KEY_CHOICE_PARAMETERS: &str = "fcf503b8-1c06-454a-970c-06413e64aee5";

pub const WRAPPER_LINK_BY_TYPE: &str = "9ad557b1-249e-48dc-824b-3e149ecf10a6";
pub const WRAPPER_FILL_CHECKING: &str = "98ea8e5a-b586-442b-b944-6e3447734aa7";
pub const WRAPPER_CREATE_ON_INPUT: &str = "ad3615c5-aae6-4725-89be-91827523abd9";
pub const WRAPPER_TYPE_REDUCTION_MODE: &str = "502b7765-f89c-4fd0-924f-0a28d3dc09b7";
pub const WRAPPER_QUICK_CHOICE: &str = "ace3fd07-11b2-477e-ab7f-36f0ea37c8dd";
pub const WRAPPER_CHOICE_HISTORY_ON_INPUT: &str = "12ca4003-ac70-450e-b897-37faf86bd313";
pub const WRAPPER_DATA_HISTORY: &str = "d46ea122-3201-4e5e-bed4-e669c6e463c8";
pub const WRAPPER_FULL_TEXT_SEARCH: &str = "3b8e6bdd-d648-49d5-af2f-d46d84f87dd5";
pub const WRAPPER_CHOICE_PARAMETER_LINKS: &str = "b76a58b9-2a56-4e46-bb31-8e04ad9f31ae";
pub const WRAPPER_CHOICE_PARAMETERS: &str = "f2eaae14-91a7-47b9-9d69-097877f41580";

/// `<MetaDataObject>` XML namespace declarations for 8.3.x (`2.20` and earlier).
pub const META_XML_NAMESPACES_V2_20: &str = r#"xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#;

/// `<MetaDataObject>` XML namespace declarations for 8.5.x (`2.21` / `2.22`, adds `xmlns:pal`).
pub const META_XML_NAMESPACES_V2_21: &str = r#"xmlns="http://v8.1c.ru/8.3/MDClasses" xmlns:app="http://v8.1c.ru/8.2/managed-application/core" xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" xmlns:cmi="http://v8.1c.ru/8.2/managed-application/cmi" xmlns:ent="http://v8.1c.ru/8.1/data/enterprise" xmlns:lf="http://v8.1c.ru/8.2/managed-application/logform" xmlns:pal="http://v8.1c.ru/8.1/data/ui/colors/palette" xmlns:style="http://v8.1c.ru/8.1/data/ui/style" xmlns:sys="http://v8.1c.ru/8.1/data/ui/fonts/system" xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:v8ui="http://v8.1c.ru/8.1/data/ui" xmlns:web="http://v8.1c.ru/8.1/data/ui/colors/web" xmlns:win="http://v8.1c.ru/8.1/data/ui/colors/windows" xmlns:xen="http://v8.1c.ru/8.3/xcf/enums" xmlns:xpr="http://v8.1c.ru/8.3/xcf/predef" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance""#;

pub fn meta_xml_namespaces_for_version(version: &str) -> &'static str {
    let major_minor = version
        .split_once('.')
        .and_then(|(major, minor)| Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?)));
    if major_minor.is_some_and(|v| v >= (2, 21)) {
        META_XML_NAMESPACES_V2_21
    } else {
        META_XML_NAMESPACES_V2_20
    }
}
