//! Extension slots for the 8.5.1.1621 and 8.5.4.2145 sweeps.
use crate::form_v85_rules::{FORM_FIELD_TAGS, FactSource};

/// Scalar slots added by the two isolated 8.5 sweeps. Use tail-relative
/// addresses because optional services and counted entries shift the suffix.
/// Both directions obtain codes and omission values from the slot oracle.
fn measured_scalars(tag: &str) -> &'static [(&'static str, FactSource)] {
    use FactSource::{Bag, BagMember, Item, ItemMember, Root};
    match tag {
        "Form" => &[("ScaleVariant", Root(11))],
        "Button" => &[
            ("BackPictureEffect", Item("34", 2)),
            ("CardPictureAndTitleAlign", Item("34", 3)),
            ("PictureHeight", Item("34", 4)),
            ("PictureLocation", ItemMember("34", 47)),
        ],
        "Table" => &[
            ("MaxCardHeight", Item("73", 19)),
            ("CardBehaviorOnVerticalCompression", Item("73", 20)),
        ],
        "UsualGroup" => &[
            ("BackPictureEffect", Bag("38", 1)),
            ("CardRepresentationType", Bag("38", 5)),
            ("ChildItemsTitleLocation", Bag("38", 10)),
        ],
        "Page" => &[("ChildItemsTitleLocation", Bag("22", 2))],
        "RadioButtonField" => &[("TumblerRepresentation", Bag("11", 0))],
        "SpreadSheetDocumentField" => &[(
            "SpreadsheetDocumentMultipleSelectionPanelViewMode",
            Bag("15", 1),
        )],
        "ProgressBarField" => &[("Orientation", BagMember("4", 7))],
        "TrackBarField" => &[("Orientation", BagMember("2", 8))],
        _ => &[],
    }
}

const FIELD_APPEARANCE: (&str, FactSource) = ("AppearanceInCard", FactSource::Item("48", 6));

pub const FIELD_REVISION: &str = "48";
pub const INPUT_TAG: &str = "InputField";
pub const INPUT_BAG: &str = "38";
pub const OMITTED_DIMENSION: u32 = 0;
pub const SERVER_BEHAVIOR: &str = "OnMainServerUnavalableBehavior";

pub fn scalars(tag: &str) -> impl Iterator<Item = (&'static str, FactSource)> {
    measured_scalars(tag)
        .iter()
        .copied()
        .chain(FORM_FIELD_TAGS.contains(&tag).then_some(FIELD_APPEARANCE))
}

pub const MULTIPLE_PICTURE: &str = "MultipleValuesPicture";
pub const PICTURE_DECORATION: &str = "PictureDecoration";
pub const DECORATION_BAG_2_22: &str = "8";
pub const BLACK_COLOR: &str = "{3,0,{0}}";
pub const AUTO_EDIT: &str = "AutoEditMode";
pub const AUTO: &str = "Auto";
pub const ENTER_ON_INPUT: &str = "EnterOnInput";
pub const BUTTON_IMPORTANCE: FactSource = FactSource::Item("34", 5);
pub const TABLE_COMPLEX_SETTINGS_MEMBER: usize = 58;
pub const BUTTON_SERVER: FactSource = FactSource::ItemMember("34", 51);

/// XML defaults which the paired-corpus loader expresses through absence.
pub fn omitted_input(tag: &str, name: &str, value: &str) -> bool {
    matches!(
        (tag, name, value),
        ("Form" | "Page" | "UsualGroup", "Group", "Auto")
            | ("Form", "WindowOpeningMode", "Auto")
            | ("UsualGroup", "ScrollOnCompress", "auto")
            | ("Table", "CommandBarLocation", "Auto")
            | ("InputField", "AutoChoiceIncomplete" | "QuickChoice", "auto")
            | ("InputField", "ChoiceFoldersAndItems", "Auto")
    )
}

/// Two properties also occur as companions of a measured input.
pub fn period_companion(name: &str, value: Option<&str>) -> bool {
    match name {
        AUTO_EDIT => value.is_none_or(|v| v == "true"),
        "CellHyperlinkRepresentation" => value == Some("Show"),
        _ => false,
    }
}

/// Scalar extension members with no XML projection. Offsets are relative
/// to the suffix, never to the variable-length record. Exclude generated
/// service counts and paired values such as ScrollOnCompress.
pub fn unprojected_item_defaults(revision: &str) -> &'static [(usize, &'static str)] {
    match revision {
        "48" => &[(5, "0"), (9, "0"), (10, "1"), (11, "2")],
        "73" => &[(21, "0"), (22, "0")],
        _ => &[],
    }
}

/// Only the first two ColumnGroup members and the AutoCommandBar
/// extension have no XML projection in these group bags.
pub fn unprojected_bag_defaults(
    revision: &str,
    kind: Option<&str>,
    bag: Option<&str>,
) -> &'static [&'static str] {
    let count = match (revision, kind, bag) {
        ("22", Some("2"), Some("5")) => 2,
        ("22", Some("9"), Some("1")) => 1,
        _ => return &[],
    };
    crate::form::FORM_BAG_REVISIONS
        .iter()
        .find(|spec| {
            spec.owner_v8_3_rev == revision
                && Some(spec.kind_code) == kind
                && Some(spec.bag_v8_5_1_rev) == bag
        })
        .and_then(|spec| spec.appended_defaults.get(..count))
        .unwrap_or_default()
}
