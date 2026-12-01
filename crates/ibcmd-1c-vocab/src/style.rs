//! Style codes: the standard style items and the web and style palettes.

pub fn standard_style_item_for_code(code: i32) -> Option<(usize, &'static str)> {
    let name = match code {
        -1 => "FormBackColor",
        -3 => "FormTextColor",
        -7 => "ButtonBackColor",
        -10 => "FieldBackColor",
        -11 => "FieldTextColor",
        -13 => "FieldAlternativeBackColor",
        -14 => "FieldSelectionBackColor",
        -15 => "FieldSelectedTextColor",
        -16 => "SpecialTextColor",
        -17 => "NegativeTextColor",
        -18 => "ControlBorder",
        -20 => "TextFont",
        -21 => "ButtonTextColor",
        -22 => "BorderColor",
        -23 => "ToolTipBackColor",
        -24 => "ToolTipTextColor",
        -25 => "ReportHeaderBackColor",
        -26 => "ReportGroup1BackColor",
        -27 => "ReportGroup2BackColor",
        -28 => "ReportLineColor",
        -30 => "SmallTextFont",
        -31 => "NormalTextFont",
        -32 => "LargeTextFont",
        -33 => "ExtraLargeTextFont",
        -34 => "ButtonBorderColor",
        -35 => "TableHeaderBackColor",
        -36 => "TableHeaderTextColor",
        -37 => "TableFooterBackColor",
        -38 => "TableFooterTextColor",
        -42 => "NavigationColor",
        -43 => "AuxiliaryNavigationColor",
        -44 => "ActivityColor",
        -46 => "AccentColor",
        -47 => "ImportantColor",
        // Platform 8.5 standard style fonts. 8.5.1.1150 BSP: every form item
        // and style item that carries exactly one style font pairs the code
        // with the native `ref` without exception (`fontcodes.py`).
        -48 => "TitleLevel1",
        -50 => "TitleLevel3",
        -51 => "TitleLevel4",
        -52 => "TitleLevel5",
        -53 => "TextLevel1",
        -54 => "TextLevel2",
        -55 => "TextLevel3",
        -56 => "SubtitleLevel1",
        -57 => "SubtitleLevel2",
        -59 => "TitleLevel2",
        _ => return None,
    };
    let order = STANDARD_STYLE_ITEM_CODES
        .iter()
        .position(|item_code| *item_code == code)?;
    Some((order, name))
}

/// The inverse of the style reader's single standard-item table. Keeping the
/// source writer on this table covers the 8.5 colour/font additions too.
pub fn standard_style_item_code_for_name(name: &str) -> Option<i32> {
    STANDARD_STYLE_ITEM_CODES
        .iter()
        .copied()
        .find(|code| standard_style_item_for_code(*code).is_some_and(|(_, found)| found == name))
}

const STANDARD_STYLE_ITEM_CODES: &[i32] = &[
    -1, -3, -7, -21, -10, -11, -14, -15, -13, -23, -24, -16, -17, -22, -25, -26, -27, -28, -18,
    -20, -30, -31, -32, -33, -34, -35, -36, -37, -38, -44, -42, -43, -46, -47, -48, -50, -51, -52,
    -53, -54, -55, -56, -57, -59,
];

/// Codes 49/61/78/110/115/117/123/127/129/131 (GhostWhite/Lavender/
/// LightSteelBlue/PaleTurquoise/Pink/PowderBlue/Salmon/Sienna/SkyBlue/
/// SlateGray) are evidenced on all 10 `StyleItems` real ERP УХ 3.2.12.6
/// bytes leave `missing` at 2ccd98f for exactly this reason: `parse_style_
/// item_properties_from_text` -> `parse_style_color_value` -> here returns
/// `None` for any code this function does not recognize, which refuses the
/// *entire* StyleItem (not a partial result) -- one unmapped color code is
/// indistinguishable from "no legacy family decoder recognized this
/// storage entry" in the export report. Each value here was read directly
/// off the platform's own native `<Value xsi:type="v8ui:Color">web:
/// <Name></Value>` for that exact object (not inferred from .NET's
/// KnownColor numbering, which this table's existing gaps/duplicates --
/// e.g. `27`/`31` both `DarkGreen`, `94`/`105` both `Orange` -- already show
/// does not hold platform-wide).
pub fn style_web_color_name(code: i32) -> Option<&'static str> {
    match code {
        1 => Some("web:AliceBlue"),
        2 => Some("web:AntiqueWhite"),
        3 => Some("web:Aqua"),
        4 => Some("web:Aquamarine"),
        5 => Some("web:Azure"),
        6 => Some("web:Beige"),
        7 => Some("web:Bisque"),
        8 => Some("web:Black"),
        9 => Some("web:BlanchedAlmond"),
        10 => Some("web:Blue"),
        11 => Some("web:BlueViolet"),
        12 => Some("web:Brown"),
        13 => Some("web:BurlyWood"),
        14 => Some("web:CadetBlue"),
        15 => Some("web:Chartreuse"),
        16 => Some("web:Chocolate"),
        17 => Some("web:Coral"),
        18 => Some("web:CornFlowerBlue"),
        19 => Some("web:CornSilk"),
        20 => Some("web:Cream"),
        21 => Some("web:Crimson"),
        22 => Some("web:Cyan"),
        23 => Some("web:DarkBlue"),
        24 => Some("web:DarkCyan"),
        25 => Some("web:DarkGoldenRod"),
        26 => Some("web:DarkGray"),
        27 => Some("web:DarkGreen"),
        28 => Some("web:DarkKhaki"),
        29 => Some("web:DarkMagenta"),
        30 => Some("web:DarkOliveGreen"),
        31 => Some("web:DarkOrange"),
        32 => Some("web:DarkOrchid"),
        33 => Some("web:DarkRed"),
        34 => Some("web:DarkSalmon"),
        35 => Some("web:DarkSeaGreen"),
        36 => Some("web:DarkSlateBlue"),
        37 => Some("web:DarkSlateGray"),
        38 => Some("web:DarkTurquoise"),
        39 => Some("web:DarkViolet"),
        40 => Some("web:DeepPink"),
        41 => Some("web:DeepSkyBlue"),
        42 => Some("web:DimGray"),
        43 => Some("web:DodgerBlue"),
        44 => Some("web:FireBrick"),
        45 => Some("web:FloralWhite"),
        46 => Some("web:ForestGreen"),
        47 => Some("web:Fuchsia"),
        48 => Some("web:Gainsboro"),
        49 => Some("web:GhostWhite"),
        50 => Some("web:Gold"),
        51 => Some("web:Goldenrod"),
        52 => Some("web:Gray"),
        53 => Some("web:Green"),
        54 => Some("web:GreenYellow"),
        55 => Some("web:HoneyDew"),
        56 => Some("web:HotPink"),
        57 => Some("web:IndianRed"),
        58 => Some("web:Indigo"),
        59 => Some("web:Ivory"),
        60 => Some("web:Khaki"),
        61 => Some("web:Lavender"),
        62 => Some("web:LavenderBlush"),
        63 => Some("web:LawnGreen"),
        64 => Some("web:LemonChiffon"),
        65 => Some("web:LightBlue"),
        66 => Some("web:LightCoral"),
        67 => Some("web:LightCyan"),
        68 => Some("web:LightGoldenRod"),
        69 => Some("web:LightGoldenRodYellow"),
        70 => Some("web:LightGreen"),
        71 => Some("web:LightGray"),
        72 => Some("web:LightPink"),
        73 => Some("web:LightSalmon"),
        74 => Some("web:LightSeaGreen"),
        75 => Some("web:LightSkyBlue"),
        76 => Some("web:LightSlateBlue"),
        77 => Some("web:LightSlateGray"),
        78 => Some("web:LightSteelBlue"),
        79 => Some("web:LightYellow"),
        80 => Some("web:Lime"),
        81 => Some("web:LimeGreen"),
        82 => Some("web:Linen"),
        83 => Some("web:Magenta"),
        84 => Some("web:Maroon"),
        85 => Some("web:MediumAquaMarine"),
        86 => Some("web:MediumBlue"),
        87 => Some("web:MediumGray"),
        88 => Some("web:MediumGreen"),
        89 => Some("web:MediumOrchid"),
        90 => Some("web:MediumPurple"),
        91 => Some("web:MediumSeaGreen"),
        92 => Some("web:MediumSlateBlue"),
        93 => Some("web:MediumSpringGreen"),
        94 => Some("web:MediumTurquoise"),
        95 => Some("web:MediumVioletRed"),
        96 => Some("web:MidnightBlue"),
        97 => Some("web:MintCream"),
        98 => Some("web:MistyRose"),
        99 => Some("web:Moccasin"),
        100 => Some("web:NavajoWhite"),
        101 => Some("web:Navy"),
        102 => Some("web:OldLace"),
        103 => Some("web:Olive"),
        104 => Some("web:Olivedrab"),
        105 => Some("web:Orange"),
        106 => Some("web:OrangeRed"),
        107 => Some("web:Orchid"),
        108 => Some("web:PaleGoldenrod"),
        109 => Some("web:PaleGreen"),
        110 => Some("web:PaleTurquoise"),
        111 => Some("web:PaleVioletRed"),
        112 => Some("web:PapayaWhip"),
        113 => Some("web:PeachPuff"),
        114 => Some("web:Peru"),
        115 => Some("web:Pink"),
        116 => Some("web:Plum"),
        117 => Some("web:PowderBlue"),
        118 => Some("web:Purple"),
        119 => Some("web:Red"),
        120 => Some("web:RosyBrown"),
        121 => Some("web:RoyalBlue"),
        122 => Some("web:SaddleBrown"),
        123 => Some("web:Salmon"),
        124 => Some("web:SandyBrown"),
        125 => Some("web:Seagreen"),
        126 => Some("web:SeaShell"),
        127 => Some("web:Sienna"),
        128 => Some("web:Silver"),
        129 => Some("web:SkyBlue"),
        130 => Some("web:SlateBlue"),
        131 => Some("web:SlateGray"),
        132 => Some("web:Snow"),
        133 => Some("web:SpringGreen"),
        134 => Some("web:SteelBlue"),
        135 => Some("web:Tan"),
        136 => Some("web:Teal"),
        137 => Some("web:Thistle"),
        138 => Some("web:Tomato"),
        139 => Some("web:Turquoise"),
        140 => Some("web:Violet"),
        141 => Some("web:VioletRed"),
        142 => Some("web:Wheat"),
        143 => Some("web:White"),
        144 => Some("web:WhiteSmoke"),
        145 => Some("web:Yellow"),
        146 => Some("web:YellowGreen"),
        _ => None,
    }
}

pub fn style_win_color_name(code: i32) -> Option<&'static str> {
    match code {
        -2 => Some("win:MiddleGradientInactiveCaption"),
        -1 => Some("win:MiddleGradientActiveCaption"),
        0 => Some("win:ScrollBar"),
        1 => Some("win:Desktop"),
        2 => Some("win:ActiveTitleBar"),
        3 => Some("win:InactiveTitleBar"),
        4 => Some("win:MenuBar"),
        5 => Some("win:WindowBackground"),
        6 => Some("win:WindowFrame"),
        7 => Some("win:MenuItemText"),
        8 => Some("win:WindowText"),
        9 => Some("win:ActiveTitleBarText"),
        10 => Some("win:ActiveBorder"),
        11 => Some("win:InactiveBorder"),
        12 => Some("win:ApplicationWorkspace"),
        13 => Some("win:Highlight"),
        14 => Some("win:HighlightText"),
        15 => Some("win:ButtonFace"),
        16 => Some("win:ButtonShadow"),
        17 => Some("win:DisabledText"),
        18 => Some("win:ButtonText"),
        19 => Some("win:InactiveTitleBarText"),
        20 => Some("win:ButtonHighlight"),
        21 => Some("win:ButtonDarkShadow"),
        22 => Some("win:ButtonLightShadow"),
        23 => Some("win:ToolTipText"),
        24 => Some("win:ToolTip"),
        26 => Some("win:HotLight"),
        27 => Some("win:GradientActiveCaption"),
        28 => Some("win:GradientInactiveCaption"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_style_items_match_native_1c_export_order() {
        let codes = [-1, -3, -7, -21, -10, -11, -14, -15, -13, -23];
        let orders: Vec<(usize, &str)> = codes
            .into_iter()
            .map(|code| standard_style_item_for_code(code).expect("known standard style code"))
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
}
