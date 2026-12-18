//! Native first-publication vocabulary for the coupled process/task graph.
pub const BUSINESS_PROCESS: &str = "BusinessProcess";
pub const TASK: &str = "Task";
pub const TASK_PREFIX: &str = "Task.";
pub const FORM_KIND: &str = "Form";
pub const PROCESS_CLASS: &str = "fcd3404e-1523-48ce-9bc0-ecdb822684a1";
pub const TASK_CLASS: &str = "3e63355c-1378-4953-be9b-1deb5fb6bec5";
pub const TASK_OWNER_TAG: i64 = 33;
pub const TASK_OWNER_FIELDS: usize = 52;
/// Native CF staging/promotion can retain non-nil UUIDs at these two nil
/// layout positions. Neither position has an XML property or a measured
/// first-publication cache/schema consequence. No other slot is projected.
pub const TASK_RESERVED_UUID_SLOTS: [usize; 2] = [13, 14];
pub const ADDRESS_CLASS: &str = "e97c0570-251c-4566-b0f1-10686820f143";
pub const TASK_FORM_CLASS: &str = "3f58cbfb-4172-4e54-be49-561a579bb38b";
pub const PROCESS_REF_SET: &str = "214fa4d8-6ba4-4748-a5e1-6332b5887780";
pub const POINT_REF_SET: &str = "11e5f865-1501-40c6-b4d4-022095a296a5";
pub const PROCESS_OBJECT_SET: &str = "1ea9fa7c-007b-4d21-8e10-1c311e80703f";
pub const TASK_REF_SET: &str = "6291e9b3-8df5-44e1-b6b2-d9fe008016c0";
pub const TASK_OBJECT_SET: &str = "f2e2c026-7780-42d0-8008-4d5ba4a2432e";
pub const PROCESS_TABLE: &str = "BPr";
pub const POINT_TABLE: &str = "BPrPoints";
pub const TASK_TABLE: &str = "Task";
pub const RUSSIAN_PROCESS: &str = "БизнесПроцесс";
pub const RUSSIAN_TASK: &str = "Задача";
pub const POINTS_SUFFIX: &str = "Points";
pub const RUSSIAN_POINTS: &str = "Точки";
pub const POINT_REF: &str = "BusinessProcessRoutePointRef";
pub const POINT_REF_CATEGORY: &str = "RoutePointRef";
pub const PROCESS_LINK_PROPERTY: &str = "18";
pub const OBJECT_SLOT: u32 = 0;
pub const REF_SLOT: u32 = 2;
pub const POINT_REF_SLOT: u32 = 10;
pub const PROCESS_SLOTS: &[(&str, u32)] = &[
    ("Object", OBJECT_SLOT),
    ("Ref", REF_SLOT),
    ("Selection", 4),
    ("List", 6),
    ("Manager", 8),
    (POINT_REF_CATEGORY, POINT_REF_SLOT),
];
pub const TASK_SLOTS: &[(&str, u32)] = &[
    ("Object", OBJECT_SLOT),
    ("Ref", REF_SLOT),
    ("Selection", 4),
    ("List", 6),
    ("Manager", 8),
];
pub const PRESENTATIONS: &[&str] = &[
    "ObjectPresentation",
    "ExtendedObjectPresentation",
    "ListPresentation",
    "ExtendedListPresentation",
    "Explanation",
];
pub const STRING_NUMBER: &str = "String";
pub const VARIABLE: &str = "Variable";
pub const FIXED: &str = "Fixed";
pub const NONPERIODICAL: &str = "Nonperiodical";
pub const DONT_USE: &str = "DontUse";
pub const DONT_INDEX: &str = "DontIndex";
pub const ADDRESS_KIND: &str = "AddressingAttribute";
pub const STRING_PATTERN_TAG: &str = "S";
pub const FLOWCHART_SUFFIX: &str = "7";
pub const FLOWCHART_VERSION: i64 = 5;
pub const FLOWCHART_SCHEME_VERSION: i64 = 1;
pub const ITEM_BASE_VERSION: i64 = 4;
pub const POINT_HEAD_VERSION: i64 = 4;
pub const CONNECTION: i64 = 1;
pub const DECORATION: i64 = 0;
pub const DECORATION_VERSION: i64 = 2;
pub const DECORATION_GEOMETRY_VERSION: i64 = 6;
pub const DECORATION_PICTURE_SIZES: &[i64] = &[0, 2, 4];
pub const ACTIVITY: i64 = 5;
pub const CONDITION: i64 = 4;
/// Native measured point code, wrapper version, wrapper field count, and
/// the exact typed geometry's kind-specific tail. Decoration has no point
/// semantics but is not an admitted first-publication body shape here.
pub const FLOWCHART_POINTS: &[(i64, i64, usize, &[i64], usize)] = &[
    (2, 2, 4, &[1], 1),
    (3, 2, 4, &[1], 1),
    (4, 1, 4, &[3], 1),
    (5, 8, 8, &[3, 2, 0], 7),
    (9, 0, 4, &[1], 1),
];
pub const SHAPE_GEOMETRY_VERSION: i64 = 5;
pub const LINE_GEOMETRY_VERSION: i64 = 6;
pub const STYLE_LEGACY_VERSION: i64 = 6;
pub const STYLE_LEGACY_FIELDS: usize = 13;
pub const STYLE_VERSION: i64 = 7;
pub const STYLE_FIELDS: usize = 14;
pub const LINE_RECORD_VERSION: i64 = 4;
pub const CONNECTION_VERSION: i64 = 3;
pub const PICTURE_LEGACY_VERSION: i64 = 3;
pub const PICTURE_LEGACY_EMPTY_FIELDS: usize = 8;
pub const PICTURE_RECORD_VERSION: i64 = 4;
pub const PICTURE_EMPTY_FIELDS: usize = 9;
pub const COLOR_LEGACY_VERSION: i64 = 3;
pub const COLOR_MODERN_VERSION: i64 = 4;
pub const AUTO_FONT_LEGACY_VERSION: i64 = 7;
pub const AUTO_FONT_MODERN_VERSION: i64 = 8;
pub const AUTO_FONT_FIELDS: &[i64] = &[3, 0, 1, 100];
pub const PLATFORM_COLOR: i64 = 3;
pub const AUTO_COLOR: i64 = 4;
pub const MEASURED_STYLE_COLORS: &[i64] = &[-10, -22, -3];
pub const EMPTY_PICTURE_KIND: i64 = 0;
pub const INLINE_PICTURE_KIND: i64 = 3;
pub const BASE64_MARKER: &str = "#base64:";
pub const PRINT_PARAMETER_IDS: &[i64] = &[0, 1, 3, 4, 6, 7, 8, 9, 13, 15, 16];
pub const PRINT_VALUE_TYPE: &str = "N";
pub const MAX_ROUTE_ORDER: u64 = 9_999_999_999;
