//! The platform's standard style items, by the code a native slot stores.
//!
//! One table covers both kinds: the colours (`-1`..`-47`) and the fonts
//! (`-20`, `-30`..`-33` and the 8.5 additions `-48`, `-50`..`-57`, `-59`). The
//! canonical
//! `order` is the order the reader hands out, and the writer reads the same
//! table back, so a code cannot be readable and unwritable at once.
//!
//! Platform 8.5 standard style fonts: 8.5.1.1150 BSP pairs each code with its
//! name on every item and style item that carries exactly one. The five
//! pre-8.5 fonts are the ones a `style:` reference can name which no
//! `StyleItems\<name>.xml` declares, and none of their codes collides with a
//! colour.
//!
//! #### Form-corpus evidence
//!
//! Style-palette entries of colour space `3`, read off every space-3 colour the
//! platform writes on the native form dumps of 1С:Управление торговлей
//! 11.5.27.75; the observation count of each code follows its row. The form
//! writer kept its own copy of these 27 codes for a while, and every one of
//! them already agreed with the descriptor reader's table -- which is why the
//! two copies could be checked against each other and then replaced by this
//! one.
//!
//! | code | name | note |
//! | ---: | --- | --- |
//! | -1 | `FormBackColor` | 120 |
//! | -3 | `FormTextColor` | 339 |
//! | -7 | `ButtonBackColor` | 68 |
//! | -10 | `FieldBackColor` | 37 |
//! | -11 | `FieldTextColor` | 14 |
//! | -13 | `FieldAlternativeBackColor` | 11 |
//! | -14 | `FieldSelectionBackColor` | 26 |
//! | -15 | `FieldSelectedTextColor` | 86 |
//! | -16 | `SpecialTextColor` | 98 |
//! | -17 | `NegativeTextColor` | 4 |
//! | -21 | `ButtonTextColor` | 951 |
//! | -22 | `BorderColor` | 35 |
//! | -23 | `ToolTipBackColor` | 169 |
//! | -24 | `ToolTipTextColor` | 108 |
//! | -25 | `ReportHeaderBackColor` | 7 |
//! | -26 | `ReportGroup1BackColor` | 3 |
//! | -27 | `ReportGroup2BackColor` | 5 |
//! | -28 | `ReportLineColor` | 1 |
//! | -34 | `ButtonBorderColor` | 23 |
//! | -35 | `TableHeaderBackColor` | 87 |
//! | -36 | `TableHeaderTextColor` | 19 |
//! | -37 | `TableFooterBackColor` | 3 |
//! | -42 | `NavigationColor` | 5 |
//! | -43 | `AuxiliaryNavigationColor` | 2 |
//! | -44 | `ActivityColor` | 3 |
//! | -46 | `AccentColor` | 63 |
//! | -47 | `ImportantColor` | 32 |

/// What a standard style item stores.
///
/// `Border` is the control border (`-18`, `ControlBorder`): it is neither a
/// colour nor a font, so the colour and font lookups must not answer with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Color,
    Font,
    Border,
}

/// One row of the platform's standard style items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StyleItem {
    /// The code a native slot stores (negative for every platform item).
    pub code: i32,
    /// The position in the canonical reader order.
    pub order: usize,
    /// The platform's name, without the `style:` prefix.
    pub name: &'static str,
    pub kind: Kind,
}

/// The platform's standard style items in their canonical reader order.
#[rustfmt::skip]
pub const STYLE_ITEMS: &[StyleItem] = &[
    StyleItem { code: -1, order: 0, name: "FormBackColor", kind: Kind::Color },
    StyleItem { code: -3, order: 1, name: "FormTextColor", kind: Kind::Color },
    StyleItem { code: -7, order: 2, name: "ButtonBackColor", kind: Kind::Color },
    // Likewise `-21` occurs once, in
    // `ПечатьПодарочныхСертификатов/.../ПодарочныйСертификат`, whose
    // palette is `-1, -3, -21, -16` and which publishes exactly
    // `ButtonTextColor` and `SpecialTextColor`. `-16` is
    // `SpecialTextColor` in all 13 documents that carry it, which
    // leaves `ButtonTextColor` for `-21`.
    StyleItem { code: -21, order: 3, name: "ButtonTextColor", kind: Kind::Color },
    StyleItem { code: -10, order: 4, name: "FieldBackColor", kind: Kind::Color },
    StyleItem { code: -11, order: 5, name: "FieldTextColor", kind: Kind::Color },
    StyleItem { code: -14, order: 6, name: "FieldSelectionBackColor", kind: Kind::Color },
    // `-15` is `FieldSelectedTextColor`, not `ButtonTextColor`, which
    // `-21` above already accounts for. Two ERP УХ 3.2.12.6 documents
    // pair it unambiguously: `Catalogs/ИнвестиционныеПрограммы/
    // Templates/МакетИтоговогоОтчетаИПР` carries `-1`, `-3`, `-13`,
    // `-15`, a Windows colour and `-22`, and publishes `BorderColor`
    // six times, `FieldAlternativeBackColor` six times and
    // `FieldSelectedTextColor` twice -- no `ButtonTextColor` at all;
    // `DataProcessors/АнализЗаполненияПоказателей/Templates/
    // ШаблонПротоколаТестирования` carries `-10`, `-13`, `-15` and a
    // configuration style item and publishes `FieldBackColor`,
    // `FieldAlternativeBackColor`, `ДосьеРамкаСтрокиЦвет` and one
    // `FieldSelectedTextColor`.
    StyleItem { code: -15, order: 7, name: "FieldSelectedTextColor", kind: Kind::Color },
    // Evidence (native 1С:УТ 11.5.27.75): `-13` occurs in exactly one
    // document, `ПечатьСтатусовТоваровФСС/.../ДанныеПроверкиТоваровФСС`,
    // whose palette is `-1, -3, -13` and whose only published style name
    // is `FieldAlternativeBackColor` - `-1` and `-3` publish nothing
    // there, so no other slot can account for it.
    StyleItem { code: -13, order: 8, name: "FieldAlternativeBackColor", kind: Kind::Color },
    StyleItem { code: -23, order: 9, name: "ToolTipBackColor", kind: Kind::Color },
    StyleItem { code: -24, order: 10, name: "ToolTipTextColor", kind: Kind::Color },
    StyleItem { code: -16, order: 11, name: "SpecialTextColor", kind: Kind::Color },
    StyleItem { code: -17, order: 12, name: "NegativeTextColor", kind: Kind::Color },
    StyleItem { code: -22, order: 13, name: "BorderColor", kind: Kind::Color },
    StyleItem { code: -25, order: 14, name: "ReportHeaderBackColor", kind: Kind::Color },
    StyleItem { code: -26, order: 15, name: "ReportGroup1BackColor", kind: Kind::Color },
    StyleItem { code: -27, order: 16, name: "ReportGroup2BackColor", kind: Kind::Color },
    StyleItem { code: -28, order: 17, name: "ReportLineColor", kind: Kind::Color },
    StyleItem { code: -18, order: 18, name: "ControlBorder", kind: Kind::Border },
    StyleItem { code: -20, order: 19, name: "TextFont", kind: Kind::Font },
    StyleItem { code: -30, order: 20, name: "SmallTextFont", kind: Kind::Font },
    StyleItem { code: -31, order: 21, name: "NormalTextFont", kind: Kind::Font },
    StyleItem { code: -32, order: 22, name: "LargeTextFont", kind: Kind::Font },
    StyleItem { code: -33, order: 23, name: "ExtraLargeTextFont", kind: Kind::Font },
    StyleItem { code: -34, order: 24, name: "ButtonBorderColor", kind: Kind::Color },
    StyleItem { code: -35, order: 25, name: "TableHeaderBackColor", kind: Kind::Color },
    StyleItem { code: -36, order: 26, name: "TableHeaderTextColor", kind: Kind::Color },
    StyleItem { code: -37, order: 27, name: "TableFooterBackColor", kind: Kind::Color },
    StyleItem { code: -38, order: 28, name: "TableFooterTextColor", kind: Kind::Color },
    StyleItem { code: -44, order: 29, name: "ActivityColor", kind: Kind::Color },
    StyleItem { code: -42, order: 30, name: "NavigationColor", kind: Kind::Color },
    StyleItem { code: -43, order: 31, name: "AuxiliaryNavigationColor", kind: Kind::Color },
    // `-46` is `AccentColor`, paired in three ERP УХ 3.2.12.6
    // documents. `Reports/РегламентированныйОтчетПрибыль/Templates/
    // СхемаВыгрузки510` carries `-1`, `-3`, two RGB slots, `-16`,
    // `-24`, `-23` and `-46`, and publishes `AccentColor` seven
    // times, `SpecialTextColor` three, `ToolTipBackColor` once and
    // `ToolTipTextColor` once -- every other slot accounts for its
    // own name. `Reports/РегламентированныйОтчетНДПИ/Templates/
    // СхемаВыгрузки507` and `.../СхемаВыгрузки508` pair the same way.
    StyleItem { code: -46, order: 32, name: "AccentColor", kind: Kind::Color },
    StyleItem { code: -47, order: 33, name: "ImportantColor", kind: Kind::Color },
    StyleItem { code: -48, order: 34, name: "TitleLevel1", kind: Kind::Font },
    StyleItem { code: -50, order: 35, name: "TitleLevel3", kind: Kind::Font },
    // 8.5.1.1529 ИТК `Reports/ИТК_СравнениеОбъектов/Templates/Макет`
    // against the 8.3.27.2214 dump of the same template (`-51`).
    StyleItem { code: -51, order: 36, name: "TitleLevel4", kind: Kind::Font },
    StyleItem { code: -52, order: 37, name: "TitleLevel5", kind: Kind::Font },
    StyleItem { code: -53, order: 38, name: "TextLevel1", kind: Kind::Font },
    StyleItem { code: -54, order: 39, name: "TextLevel2", kind: Kind::Font },
    StyleItem { code: -55, order: 40, name: "TextLevel3", kind: Kind::Font },
    StyleItem { code: -56, order: 41, name: "SubtitleLevel1", kind: Kind::Font },
    StyleItem { code: -57, order: 42, name: "SubtitleLevel2", kind: Kind::Font },
    StyleItem { code: -59, order: 43, name: "TitleLevel2", kind: Kind::Font },
];

/// The item a stored code names.
pub fn by_code(code: i32) -> Option<StyleItem> {
    STYLE_ITEMS.iter().copied().find(|item| item.code == code)
}

/// The item a platform name names.
pub fn by_name(name: &str) -> Option<StyleItem> {
    STYLE_ITEMS.iter().copied().find(|item| item.name == name)
}

/// The item a stored code names, with its canonical reader position.
pub fn order_and_name(code: i32) -> Option<(usize, &'static str)> {
    by_code(code).map(|item| (item.order, item.name))
}

/// The colour a stored code names, `None` for a font code.
pub fn color_by_code(code: i32) -> Option<StyleItem> {
    by_code(code).filter(|item| item.kind == Kind::Color)
}

/// The colour a platform name names, `None` for a font name.
pub fn color_by_name(name: &str) -> Option<StyleItem> {
    by_name(name).filter(|item| item.kind == Kind::Color)
}

/// The font a stored code names, `None` for a colour code.
pub fn font_by_code(code: i32) -> Option<StyleItem> {
    by_code(code).filter(|item| item.kind == Kind::Font)
}

/// The font a platform name names, `None` for a colour name.
pub fn font_by_name(name: &str) -> Option<StyleItem> {
    by_name(name).filter(|item| item.kind == Kind::Font)
}

/// The measured font-name domains of spreadsheet records and dialects.
///
/// Knowing a global style item does not admit its name in every record.
/// In particular, `TitleLevel1` and `SubtitleLevel2` remain numeric references
/// in the MOXCEL reader. These views select rows from [`STYLE_ITEMS`]; the
/// code/name pairs have no second table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontDomain {
    /// The predefined references the MOXCEL reader can publish by name.
    MoxelNamed,
    /// Base fonts the spreadsheet writer always encodes directly, including
    /// when a configuration declares a style item of the same name.
    MoxelBase,
    /// Fonts 8.5 names but 8.3.27.2214 publishes by code in 2.20 XML.
    /// The observed ИТК 8.3 trees use -50, -51, -54, -55 and -59 by code;
    /// the 8.5.1.1529 trees publish their names.
    MoxelV85,
}

impl FontDomain {
    fn admits(self, code: i32) -> bool {
        match self {
            Self::MoxelNamed => Self::MoxelBase.admits(code) || Self::MoxelV85.admits(code),
            Self::MoxelBase => matches!(code, -20 | -30 | -31 | -32 | -33),
            Self::MoxelV85 => matches!(code, -50 | -51 | -52 | -53 | -54 | -55 | -56 | -59),
        }
    }

    /// The domain's font for a stored code; lexical admission is the reader's.
    pub fn by_code(self, code: i32) -> Option<StyleItem> {
        font_by_code(code).filter(|item| self.admits(item.code))
    }

    /// The domain's font for a platform name, without a `style:` prefix.
    pub fn by_name(self, name: &str) -> Option<StyleItem> {
        font_by_name(name).filter(|item| self.admits(item.code))
    }

    /// The domain's fonts in canonical style-item order.
    pub fn items(self) -> impl Iterator<Item = StyleItem> {
        STYLE_ITEMS
            .iter()
            .copied()
            .filter(move |item| item.kind == Kind::Font && self.admits(item.code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The canonical reader order the export writes: the ten codes the
    /// native 1C export spells first keep that order (`-1`, `-3`, `-7`,
    /// `-21`, `-10`, `-11`, `-14`, `-15`, `-13`, `-23`), not the numeric one.
    #[test]
    fn standard_style_items_match_native_1c_export_order() {
        let codes = [-1, -3, -7, -21, -10, -11, -14, -15, -13, -23];
        let orders: Vec<(usize, &str)> = codes
            .into_iter()
            .map(|code| order_and_name(code).expect("known standard style code"))
            .collect();
        let names: Vec<&str> = orders.iter().map(|(_, name)| *name).collect();
        assert_eq!(
            names,
            vec![
                "FormBackColor",
                "FormTextColor",
                "ButtonBackColor",
                "ButtonTextColor",
                "FieldBackColor",
                "FieldTextColor",
                "FieldSelectionBackColor",
                "FieldSelectedTextColor",
                "FieldAlternativeBackColor",
                "ToolTipBackColor",
            ]
        );
        for window in orders.windows(2) {
            assert!(
                window[0].0 < window[1].0,
                "expected {} ({}) before {} ({})",
                window[0].1,
                window[0].0,
                window[1].1,
                window[1].0
            );
        }
    }

    #[test]
    fn every_row_answers_in_both_directions() {
        for item in STYLE_ITEMS {
            assert_eq!(by_code(item.code), Some(*item));
            assert_eq!(by_name(item.name), Some(*item));
            assert_eq!(STYLE_ITEMS[item.order], *item, "{}", item.name);
        }
        assert_eq!(by_code(-2), None);
        assert_eq!(by_name("NoSuchItem"), None);
    }

    #[test]
    fn colours_and_fonts_do_not_leak_into_each_other() {
        assert!(color_by_code(-1).is_some());
        assert!(font_by_code(-1).is_none());
        assert!(font_by_code(-20).is_some());
        assert!(color_by_code(-20).is_none());
        assert!(font_by_name("NormalTextFont").is_some());
        assert!(color_by_name("NormalTextFont").is_none());
    }

    #[test]
    fn spreadsheet_font_domains_select_only_their_authoritative_rows() {
        for (domain, codes) in [
            (FontDomain::MoxelBase, &[-20, -30, -31, -32, -33][..]),
            (
                FontDomain::MoxelNamed,
                &[
                    -20, -30, -31, -32, -33, -50, -51, -52, -53, -54, -55, -56, -59,
                ][..],
            ),
            (
                FontDomain::MoxelV85,
                &[-50, -51, -52, -53, -54, -55, -56, -59][..],
            ),
        ] {
            assert_eq!(
                domain.items().map(|item| item.code).collect::<Vec<_>>(),
                codes
            );
            for item in STYLE_ITEMS {
                let expected = codes.contains(&item.code).then_some(*item);
                assert_eq!(domain.by_code(item.code), expected);
                assert_eq!(domain.by_name(item.name), expected);
            }
            assert_eq!(domain.by_code(-999), None);
            assert_eq!(domain.by_name("CustomFont"), None);
        }
        assert!(font_by_name("TitleLevel1").is_some());
        assert!(font_by_name("SubtitleLevel2").is_some());
    }

    /// `ControlBorder` is a border: the colour and font lookups refuse it, and
    /// the generic lookup still names it, which is how a border record reads.
    #[test]
    fn the_control_border_is_neither_a_colour_nor_a_font() {
        assert_eq!(by_code(-18).map(|item| item.kind), Some(Kind::Border));
        assert_eq!(by_name("ControlBorder").map(|item| item.code), Some(-18));
        assert!(color_by_code(-18).is_none());
        assert!(color_by_name("ControlBorder").is_none());
        assert!(font_by_code(-18).is_none());
        assert!(font_by_name("ControlBorder").is_none());
    }

    /// Two codes the moxel reader had to pair by hand, each from a single
    /// document whose remaining slots already accounted for every other
    /// published name.
    #[test]
    fn measured_pairings_hold() {
        assert_eq!(
            color_by_code(-13).map(|item| item.name),
            Some("FieldAlternativeBackColor")
        );
        assert_eq!(
            color_by_code(-46).map(|item| item.name),
            Some("AccentColor")
        );
        assert_eq!(
            color_by_code(-21).map(|item| item.name),
            Some("ButtonTextColor")
        );
    }
}
