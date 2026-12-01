//! The platform's web-colour enumeration, by the ordinal a native slot
//! stores.
//!
//! Codes 1..=146 are the platform's own enumeration. Every code maps to one
//! name and every name to one code -- `27` is `DarkGreen` and `31` is
//! `DarkOrange` -- which every table that used to carry this palette agreed
//! on. Those copies are gone; this is the only one, so the next correction
//! happens here once. The ordinals were read off the platform's own native
//! output, not from .NET's `KnownColor` numbering, whose order is a different
//! one.
//!
//! `parse_style_item_properties_from_text` -> `parse_style_color_value` calls
//! into this enumeration and treats an unnamed code as a refusal of the
//! *entire* StyleItem, not a partial result, so a gap here is not a cosmetic
//! loss: one unmapped colour code is indistinguishable from "no legacy family
//! decoder recognized this storage entry" in the export report. That is why
//! the table is the complete platform enumeration rather than the codes one
//! corpus happened to spell.
//!
//! #### Form-corpus evidence
//!
//! Web-palette entries of colour space `2`.
//!
//! The forms corpus is the evidence for fourteen palette indexes and for one
//! correction: the platform's own form export writes `DarkOrange` at `31`,
//! while the style reader's table used to read `DarkGreen` there -- a value it
//! already gave `27`. On the remaining eight indexes the two agreed exactly.
//! Both are this one table now, so the `31` correction is the table's own.
//!
//! Five more indexes come from a join of the dumped layouts of all eight stand
//! corpora to the platform's own elements: for every item record that holds
//! exactly one space-`2` colour tuple and whose native element writes exactly
//! one `web:` value, the code and the name are forced on each other. That
//! pairing produces 32 distinct codes with no ambiguity at all -- not one code
//! maps to two names -- and it reproduced every one of the 27 codes the two
//! tables that existed then already answered, index for index, including the
//! `31` override. The five it adds are the ones neither table carried:
//! `14`/`91`/`106`/`122`/`132`. An unmapped code declines the whole colour, so
//! each of them cost the element outright.
//!
//! | code | name | note |
//! | ---: | --- | --- |
//! | 1 | `AliceBlue` | 6 |
//! | 6 | `Beige` | 7 |
//! | 14 | `CadetBlue` | 1 |
//! | 30 | `DarkOliveGreen` | 3 |
//! | 31 | `DarkOrange` | 2 |
//! | 41 | `DeepSkyBlue` | 1 |
//! | 42 | `DimGray` | 22 |
//! | 43 | `DodgerBlue` | 1 |
//! | 57 | `IndianRed` | 1 |
//! | 70 | `LightGreen` | 15 |
//! | 75 | `LightSkyBlue` | 1 |
//! | 81 | `LimeGreen` | Монитор `DataProcessors/НастройкаМониторинг/Forms/Форма`. |
//! | 91 | `MediumSeaGreen` | 6 |
//! | 125 | `Seagreen` | 1C:Документооборот `Documents/Отсутствие/Forms/ФормаДокумента` `ЗаместителиТекст` holds `{3,2,{125}}` and writes `web:Seagreen`. |
//! | 100 | `NavajoWhite` | 2 |
//! | 106 | `OrangeRed` | 2 |
//! | 109 | `PaleGreen` | 5 |
//! | 115 | `Pink` | 4 |
//! | 122 | `SaddleBrown` | 20 |
//! | 132 | `Snow` | 2 |
//! | 143 | `White` | 12 |
//! | 73 | `LightSalmon` | 2 |
//! | 80 | `Lime` | 1 |
//! | 112 | `PapayaWhip` | 2 |

/// The corpus-measured pairings behind this table.
///
/// Measured per document by pairing the palette's kind-2 slots with the
/// `d3p1:` names the platform publishes for the same document: a format
/// record cites a palette slot by index in members 5, 10, 11 and 13, so
/// counting citations per slot and names per name gives two multisets that
/// have to agree. Where the slots whose code this table already knew account
/// for their names exactly, the remaining slot and the remaining name pair
/// uniquely.
///
/// Eight codes were added that way on ERP УХ 3.2.12.6, each from at least
/// one document where the pairing is unambiguous, with no conflict between
/// documents:
///
/// | code | name | documents | citations |
/// | ---: | --- | ---: | --- |
/// | 2 | `AntiqueWhite` | 1 | 5 |
/// | 5 | `Azure` | 2 | 1, 5 |
/// | 49 | `GhostWhite` | 2 | 5, 5 |
/// | 54 | `GreenYellow` | 2 | 3, 2 |
/// | 59 | `Ivory` | 2 | 7, 7 |
/// | 61 | `Lavender` | 1 | 9 |
/// | 88 | `MediumGreen` | 2 | 11, 5 |
/// | 93 | `MediumSpringGreen` | 1 | 1 |
///
/// (`РасшифровкаАктаСверкиСФНС_5_03_АктНеЕНП` cites codes 2 and 5 the same
/// number of times and cannot separate them on its own; the two documents
/// above that carry one each do, and this one then agrees with them.)
///
/// A code the corpus does not spell used to stay a typed refusal, and an
/// unresolvable slot made the whole palette unusable rather than being
/// guessed at. With the platform's complete enumeration above there is no
/// such code left to guess at: the measured subset is evidence for the table,
/// not a filter the table applies.
///
/// The platform's web colours, by the ordinal a native slot stores.
#[rustfmt::skip]
pub const WEB_COLORS: &[(i32, &str)] = &[
    // `1` is pinned by a palette with one kind-2 slot and one published
    // web colour: ERP УХ 3.3.3.3 `DataProcessors/
    // РасшифровкаРассчитанныхЗначений/Templates/МакетРасшифровкиУсловийОплаты`
    // carries `-1`, `-3`, a configuration style item and `1`, and its
    // whole published pool holds one `d3p1:AliceBlue` and thirteen
    // `style:СерыйФонШапкиОтчета`. Leaving it unnamed refused the whole
    // palette, so that template published none of its colours or borders.
    (1, "AliceBlue"),
    (2, "AntiqueWhite"),
    (3, "Aqua"),
    (4, "Aquamarine"),
    (5, "Azure"),
    (6, "Beige"),
    (7, "Bisque"),
    (8, "Black"),
    (9, "BlanchedAlmond"),
    (10, "Blue"),
    (11, "BlueViolet"),
    (12, "Brown"),
    (13, "BurlyWood"),
    (14, "CadetBlue"),
    (15, "Chartreuse"),
    (16, "Chocolate"),
    (17, "Coral"),
    (18, "CornFlowerBlue"),
    (19, "CornSilk"),
    (20, "Cream"),
    (21, "Crimson"),
    (22, "Cyan"),
    (23, "DarkBlue"),
    (24, "DarkCyan"),
    (25, "DarkGoldenRod"),
    (26, "DarkGray"),
    (27, "DarkGreen"),
    (28, "DarkKhaki"),
    (29, "DarkMagenta"),
    (30, "DarkOliveGreen"),
    (31, "DarkOrange"),
    (32, "DarkOrchid"),
    (33, "DarkRed"),
    (34, "DarkSalmon"),
    (35, "DarkSeaGreen"),
    (36, "DarkSlateBlue"),
    (37, "DarkSlateGray"),
    (38, "DarkTurquoise"),
    (39, "DarkViolet"),
    (40, "DeepPink"),
    (41, "DeepSkyBlue"),
    (42, "DimGray"),
    (43, "DodgerBlue"),
    (44, "FireBrick"),
    (45, "FloralWhite"),
    (46, "ForestGreen"),
    (47, "Fuchsia"),
    (48, "Gainsboro"),
    (49, "GhostWhite"),
    (50, "Gold"),
    (51, "Goldenrod"),
    (52, "Gray"),
    (53, "Green"),
    (54, "GreenYellow"),
    (55, "HoneyDew"),
    (56, "HotPink"),
    (57, "IndianRed"),
    (58, "Indigo"),
    (59, "Ivory"),
    (60, "Khaki"),
    (61, "Lavender"),
    (62, "LavenderBlush"),
    (63, "LawnGreen"),
    (64, "LemonChiffon"),
    (65, "LightBlue"),
    (66, "LightCoral"),
    (67, "LightCyan"),
    (68, "LightGoldenRod"),
    (69, "LightGoldenRodYellow"),
    (70, "LightGreen"),
    (71, "LightGray"),
    (72, "LightPink"),
    (73, "LightSalmon"),
    (74, "LightSeaGreen"),
    (75, "LightSkyBlue"),
    (76, "LightSlateBlue"),
    // `77` is pinned the same way, by a palette that leaves it alone:
    // ERP УХ 3.3.3.3
    // `Catalogs/ШаблоныНазначенийПлатежей/Templates/МакетТегов` carries
    // the eight slots `-1, -3, -7, -10, 55, 77, -15, -14`, of which `55`
    // is the already-known `HoneyDew` and `77` the only other kind-2 one,
    // and the published pool holds exactly two `d3p1:HoneyDew` and one
    // `d3p1:LightSlateGray`. Leaving it unnamed refused the whole palette
    // -- a slot this table cannot name makes the candidate span
    // unparseable -- so that template published none of its eight colours
    // at all.
    (77, "LightSlateGray"),
    (78, "LightSteelBlue"),
    (79, "LightYellow"),
    (80, "Lime"),
    (81, "LimeGreen"),
    (82, "Linen"),
    (83, "Magenta"),
    (84, "Maroon"),
    (85, "MediumAquaMarine"),
    (86, "MediumBlue"),
    (87, "MediumGray"),
    (88, "MediumGreen"),
    (89, "MediumOrchid"),
    (90, "MediumPurple"),
    (91, "MediumSeaGreen"),
    (92, "MediumSlateBlue"),
    (93, "MediumSpringGreen"),
    (94, "MediumTurquoise"),
    (95, "MediumVioletRed"),
    (96, "MidnightBlue"),
    (97, "MintCream"),
    (98, "MistyRose"),
    (99, "Moccasin"),
    (100, "NavajoWhite"),
    (101, "Navy"),
    (102, "OldLace"),
    (103, "Olive"),
    (104, "Olivedrab"),
    (105, "Orange"),
    (106, "OrangeRed"),
    (107, "Orchid"),
    (108, "PaleGoldenrod"),
    (109, "PaleGreen"),
    (110, "PaleTurquoise"),
    (111, "PaleVioletRed"),
    (112, "PapayaWhip"),
    (113, "PeachPuff"),
    (114, "Peru"),
    (115, "Pink"),
    (116, "Plum"),
    (117, "PowderBlue"),
    (118, "Purple"),
    (119, "Red"),
    (120, "RosyBrown"),
    (121, "RoyalBlue"),
    (122, "SaddleBrown"),
    (123, "Salmon"),
    (124, "SandyBrown"),
    (125, "Seagreen"),
    (126, "SeaShell"),
    (127, "Sienna"),
    (128, "Silver"),
    (129, "SkyBlue"),
    (130, "SlateBlue"),
    (131, "SlateGray"),
    (132, "Snow"),
    (133, "SpringGreen"),
    (134, "SteelBlue"),
    (135, "Tan"),
    (136, "Teal"),
    (137, "Thistle"),
    (138, "Tomato"),
    (139, "Turquoise"),
    (140, "Violet"),
    (141, "VioletRed"),
    (142, "Wheat"),
    (143, "White"),
    (144, "WhiteSmoke"),
    (145, "Yellow"),
    (146, "YellowGreen"),
];

/// The platform's name for a stored ordinal.
pub fn by_code(code: i32) -> Option<&'static str> {
    WEB_COLORS
        .iter()
        .find_map(|(candidate, name)| (*candidate == code).then_some(*name))
}

/// The ordinal a platform name is stored by.
pub fn by_name(name: &str) -> Option<i32> {
    WEB_COLORS
        .iter()
        .find_map(|(code, candidate)| (candidate == &name).then_some(*code))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The writer must be able to store every name the reader can read back,
    /// and every code the platform defines must be named: a gap here refuses
    /// the whole palette that carries the code.
    #[test]
    fn the_enumeration_is_complete_and_bidirectional() {
        for code in 1..=146i32 {
            let name = by_code(code).unwrap_or_else(|| panic!("code {code} has no name"));
            assert_eq!(by_name(name), Some(code), "{name}");
        }
        assert_eq!(by_code(0), None);
        assert_eq!(by_code(147), None);
        assert_eq!(by_name("NoSuchColour"), None);
    }

    /// `31` is `DarkOrange`. The moxel table this crate replaces paired it
    /// with `DarkGreen`, which duplicated `27` and made every writer refuse
    /// `d3p1:DarkOrange` outright.
    #[test]
    fn dark_green_and_dark_orange_keep_their_own_codes() {
        assert_eq!(by_code(27), Some("DarkGreen"));
        assert_eq!(by_code(31), Some("DarkOrange"));
        assert_eq!(by_name("DarkGreen"), Some(27));
        assert_eq!(by_name("DarkOrange"), Some(31));
    }
}
