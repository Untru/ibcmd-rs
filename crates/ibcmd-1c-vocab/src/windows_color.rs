//! The platform's Windows system colours, by the ordinal a native slot
//! stores.
//!
//! The table is the platform's, not one corpus's: `-1` and `-2`
//! (`MiddleGradientActiveCaption` and `MiddleGradientInactiveCaption`) sit
//! below `ScrollBar` at `0` and continue at `26`..`28`, so a "measured on this
//! corpus" copy silently loses every code the corpus did not spell. The form
//! writer's table carried 28 of these 30 codes before the move.
//!
//! #### Form-corpus evidence
//!
//! Window-palette entries of colour space `1`, from the native form dumps.
//!
//! | code | name | note |
//! | ---: | --- | --- |
//! | 4 | `MenuBar` | 12 |
//! | 5 | `WindowBackground` | 1C:Документооборот `CommonForms/РедактированиеТабличногоДокумента` `ИмяОбласти` holds `{3,1,{5}}` and writes `win:WindowBackground`. |
//! | 11 | `InactiveBorder` |  |
//! | 24 | `ToolTip` |  |
//! | 17 | `DisabledText` | 2 |
//! | 18 | `ButtonText` | 10 |
//! | 21 | `ButtonDarkShadow` | 1 |
//! | 0 | `ScrollBar` | 1 |
//! | 2 | `ActiveTitleBar` | 3 |

/// The Windows system colours, by the ordinal a native slot stores.
#[rustfmt::skip]
pub const WINDOWS_COLORS: &[(i32, &str)] = &[
    (-2, "MiddleGradientInactiveCaption"),
    (-1, "MiddleGradientActiveCaption"),
    (0, "ScrollBar"),
    (1, "Desktop"),
    (2, "ActiveTitleBar"),
    // Code 3 is `InactiveTitleBar`, paired in two ERP УХ 3.2.12.6
    // documents. `DataProcessors/МатрицаПравДоступаВидыОтчетов/Templates/
    // Макет` carries kind-1 slots `2`, `3` and `4` and publishes
    // `ActiveTitleBar` four times, `InactiveTitleBar` once and `MenuBar`
    // once -- `2` and `4` account for their own names, so `3` is the
    // remaining one. `Documents/НастраиваемыйОтчет/Templates/
    // МакетКонтрольныеСоотношения` carries `3` as its only kind-1 slot
    // and publishes `InactiveTitleBar` eight times and no other Windows
    // colour.
    (3, "InactiveTitleBar"),
    (4, "MenuBar"),
    (5, "WindowBackground"),
    (6, "WindowFrame"),
    (7, "MenuItemText"),
    (8, "WindowText"),
    (9, "ActiveTitleBarText"),
    (10, "ActiveBorder"),
    (11, "InactiveBorder"),
    (12, "ApplicationWorkspace"),
    (13, "Highlight"),
    (14, "HighlightText"),
    // Likewise `DataProcessors/АналитическийБланкСводнаяТаблица/
    // Templates/МакетШаблонаСводнойТаблицы` carries `15` as its only
    // kind-1 slot and publishes `ButtonFace` as its only Windows colour.
    (15, "ButtonFace"),
    (16, "ButtonShadow"),
    (17, "DisabledText"),
    (18, "ButtonText"),
    (19, "InactiveTitleBarText"),
    (20, "ButtonHighlight"),
    (21, "ButtonDarkShadow"),
    (22, "ButtonLightShadow"),
    (23, "ToolTipText"),
    (24, "ToolTip"),
    (26, "HotLight"),
    (27, "GradientActiveCaption"),
    (28, "GradientInactiveCaption"),
];

/// The platform's name for a stored ordinal.
pub fn by_code(code: i32) -> Option<&'static str> {
    WINDOWS_COLORS
        .iter()
        .find_map(|(candidate, name)| (*candidate == code).then_some(*name))
}

/// The ordinal a platform name is stored by.
pub fn by_name(name: &str) -> Option<i32> {
    WINDOWS_COLORS
        .iter()
        .find_map(|(code, candidate)| (candidate == &name).then_some(*code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_answers_in_both_directions() {
        for (code, name) in WINDOWS_COLORS {
            assert_eq!(by_code(*code), Some(*name));
            assert_eq!(by_name(name), Some(*code));
        }
        assert_eq!(by_name("MiddleGradientActiveCaption"), Some(-1));
        assert_eq!(by_name("MiddleGradientInactiveCaption"), Some(-2));
        assert_eq!(by_code(25), None);
    }
}
