//! Managed-form scalar properties witnessed on 8.5.1.1529. Read and write
//! share the same physical member and native XML code table. Bag and record
//! indices address the unshifted 8.3 part; tail indices address new members.

#[derive(Debug, Clone, Copy)]
pub enum ModernScalarMember {
    ItemTail(&'static str, usize),
    BagTail(&'static str, usize),
    Record(&'static str, usize),
    Bag(&'static str, usize),
}

pub struct ModernScalarRule {
    pub tags: &'static [&'static str],
    pub element: &'static str,
    pub source: ModernScalarMember,
    pub values: &'static [(&'static str, Option<&'static str>)],
}

use ModernScalarMember::*;

const TRI_STATE: &[(&str, Option<&str>)] =
    &[("0", Some("false")), ("1", Some("true")), ("2", None)];
const PICTURE_BACKGROUND: &[(&str, Option<&str>)] = &[
    ("0", None),
    ("1", Some("DontShow")),
    ("2", Some("ShowAndIncreaseSize")),
    ("3", Some("ShowAndDontIncreaseSize")),
];

pub const MODERN_FORM_SCALARS: &[ModernScalarRule] = &[
    ModernScalarRule {
        tags: &["Button"],
        element: "ShowAsCard",
        source: ItemTail("34", 0),
        values: &[("0", None), ("1", Some("true"))],
    },
    ModernScalarRule {
        tags: &["InputField", "LabelField"],
        element: "CellMark",
        source: ItemTail("48", 1),
        values: &[
            ("0", None),
            ("1", Some("ShapeUnderTextOval")),
            ("2", Some("IconCircle")),
        ],
    },
    ModernScalarRule {
        tags: &["InputField"],
        element: "TimeChoiceMode",
        source: BagTail("38", 4),
        values: &[("0", None), ("10", Some("Interval60Minutes"))],
    },
    ModernScalarRule {
        tags: &["LabelField"],
        element: "PasswordMode",
        source: Bag("12", 11),
        values: TRI_STATE,
    },
    ModernScalarRule {
        tags: &["PictureField"],
        element: "BackgroundShowMode",
        source: BagTail("12", 0),
        values: PICTURE_BACKGROUND,
    },
    ModernScalarRule {
        tags: &["PictureDecoration"],
        element: "BackgroundShowMode",
        source: BagTail("6", 0),
        values: PICTURE_BACKGROUND,
    },
    ModernScalarRule {
        tags: &["RadioButtonField"],
        element: "HorizontalAlign",
        source: Record("48", 23),
        values: &[
            ("0", Some("Left")),
            ("1", Some("Center")),
            ("2", Some("Right")),
            ("3", None),
        ],
    },
    ModernScalarRule {
        tags: &["CheckBoxField"],
        element: "TumblerRepresentation",
        source: BagTail("13", 0),
        values: &[("0", None), ("1", Some("Text"))],
    },
    ModernScalarRule {
        tags: &["CheckBoxField"],
        element: "HorizontalStretch",
        source: BagTail("13", 1),
        values: TRI_STATE,
    },
    ModernScalarRule {
        tags: &["SpreadSheetDocumentField"],
        element: "CellActionsButtonViewMode",
        source: BagTail("15", 0),
        values: &[("0", None), ("1", Some("DontShow"))],
    },
    ModernScalarRule {
        tags: &["Table"],
        element: "MobileDeviceTableType",
        source: ItemTail("73", 16),
        values: &[("0", None), ("2", Some("Cards"))],
    },
];

/// Add the native 2.21 sibling positions which the inherited order table
/// did not yet know. Positions come from the generated native variants and
/// the pinned XML writer order; every inherited sibling keeps its rank.
pub fn complete_modern_scalar_child_order<'a>(
    tag: &str,
    existing: &'a [&'static str],
) -> std::borrow::Cow<'a, [&'static str]> {
    let positions: &[(&str, &str)] = match tag {
        "Button" => &[("OnMainServerUnavalableBehavior", "ShowAsCard")],
        "CheckBoxField" => &[
            ("CheckBoxType", "TumblerRepresentation"),
            ("EqualItemsWidth", "HorizontalStretch"),
        ],
        "InputField" => &[
            ("AutoWidthInTable", "CellMark"),
            ("ChoiceHistoryOnInput", "TimeChoiceMode"),
        ],
        "LabelField" => &[("AutoWidthInTable", "CellMark")],
        "PictureDecoration" | "PictureField" => &[("FileDragMode", "BackgroundShowMode")],
        "RadioButtonField" => &[("ToolTipRepresentation", "HorizontalAlign")],
        "SpreadSheetDocumentField" => &[("SelectionShowMode", "CellActionsButtonViewMode")],
        "Table" => &[("GroupVerticalAlign", "MobileDeviceTableType")],
        _ => return std::borrow::Cow::Borrowed(existing),
    };
    let mut order = existing.to_vec();
    for &(anchor, element) in positions {
        if !order.contains(&element)
            && let Some(rank) = order.iter().position(|name| *name == anchor)
        {
            order.insert(rank + 1, element);
        }
    }
    std::borrow::Cow::Owned(order)
}
