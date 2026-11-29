//! The platform 8.5 colour palette, by the index a colour tuple stores.
//!
//! The first eight indices are sequential; `Gray` is `15`, not `8`, so the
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_answers_in_both_directions() {
        for (name, index) in PALETTE_COLORS {
            assert_eq!(by_index(*index), Some(*name));
            assert_eq!(index_of(name), Some(*index));
        }
        assert_eq!(index_of("Gray"), Some(15));
        assert_eq!(by_index(8), None);
        assert_eq!(by_index(16), None);
    }
}
