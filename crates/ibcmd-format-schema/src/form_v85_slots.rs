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
pub fn card_dimension(name: &str, value: &str) -> Option<bool> {
    matches!(name, "MaxCardHeight" | "PictureHeight").then(|| matches!(value, "0" | "1" | "2"))
}

pub const FIELD_REVISION: &str = "48";
pub const INPUT_TAG: &str = "InputField";
pub const INPUT_BAG: &str = "38";
pub const OMITTED_DIMENSION: &str = "0";
pub const SERVER_BEHAVIOR: &str = "OnMainServerUnavalableBehavior";

pub fn scalars(tag: &str) -> impl Iterator<Item = (&'static str, FactSource)> {
    measured_scalars(tag)
        .iter()
        .copied()
        .chain(FORM_FIELD_TAGS.contains(&tag).then_some(FIELD_APPEARANCE))
}
