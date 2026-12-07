//! The platform 8.5 colour palette, by the index a colour tuple stores.
//!
//! The first nine indices are sequential; `Gray` is `15`, not `9`, so the
//! index is data and not a position in this table. The 8.5 writer stores
//! `{4,4,{<index>},5}` for a `pal:` spelling.

/// The platform 8.5 palette, by the index a colour tuple stores.
pub const PALETTE_COLORS: &[(&str, u8)] = &[
    ("FirstBrand", 0),
    ("SecondBrand", 1),
    ("Red", 2),
    ("Orange", 3),
    ("Yellow", 4),
    ("Green", 5),
    ("LightBlue", 6),
    ("Blue", 7),
    ("Violet", 8),
    ("Gray", 15),
];

/// The palette name a stored index names.
pub fn by_index(index: u8) -> Option<&'static str> {
    PALETTE_COLORS
        .iter()
        .find_map(|(name, candidate)| (*candidate == index).then_some(*name))
}

/// The index a palette name is stored by.
pub fn index_of(name: &str) -> Option<u8> {
    PALETTE_COLORS
        .iter()
        .find_map(|(candidate, index)| (candidate == &name).then_some(*index))
}

/// Recognize a canonical XML spelling of the measured modern palette, not
/// a similarly named web or style colour.
pub fn index_of_spelling(value: &str) -> Option<u8> {
    const XML_PREFIX: &str = "pal:";
    index_of(value.strip_prefix(XML_PREFIX)?)
}

/// The revision-four colour record shared by the form and spreadsheet writers.
pub fn encode_native_record(name: &str) -> Option<String> {
    let index = index_of(name)?;
    Some(format!("{{4,4,{{{index}}},5}}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_violet_index_has_a_bidirectional_palette_identity() {
        assert_eq!(index_of("Violet"), Some(8));
        assert_eq!(index_of_spelling("pal:Violet"), Some(8));
        assert_eq!(index_of_spelling("web:Violet"), None);
        assert_eq!(by_index(8), Some("Violet"));
        assert_eq!(
            encode_native_record("Violet").as_deref(),
            Some("{4,4,{8},5}")
        );
    }

    #[test]
    fn every_row_answers_in_both_directions() {
        for (name, index) in PALETTE_COLORS {
            assert_eq!(by_index(*index), Some(*name));
            assert_eq!(index_of(name), Some(*index));
        }
        assert_eq!(index_of("Gray"), Some(15));
        assert_eq!(by_index(9), None);
        assert_eq!(by_index(16), None);
        assert_eq!(
            encode_native_record("Gray").as_deref(),
            Some("{4,4,{15},5}")
        );
        assert_eq!(encode_native_record("Unknown"), None);
    }
}
