//! Planner settings of a form data attribute (планировщик).
//!
//! Two serializations of the same model:
//! * EDT sidecar `Attributes/<attr>/ExtInfo/PlannerSettings.pnrs` (sparse XML, ns
//!   `http://g5.1c.ru/v8/dt/planner/model`, root `<planner:PlannerSettings>`);
//! * Designer inline `<Settings xmlns:pl="http://v8.1c.ru/8.3/data/planner"
//!   xsi:type="pl:Planner">` inside the attribute's `<Attribute>` (dense XML).
//!
//! The model is the DENSE canonical form: a sparse EDT document is read with the
//! witnessed defaults below, and each writer regenerates its own dialect from the
//! typed fields (EDT omits default-valued fields, Designer emits every field). The
//! field set and enum literals are exactly the current-EDT 2026.2 witnessed shapes;
//! the XML codecs fail closed on any node, attribute or value outside them.

use serde::{Deserialize, Serialize};

use crate::ir::value::Lang;

/// Unmodified AutoFont (the witnessed planner font in both dialects).
fn auto_font() -> crate::ir::FontRef {
    crate::ir::FontRef {
        auto: true,
        font_ref: None,
        face_name: None,
        height: None,
        bold: None,
        italic: None,
        underline: None,
        strikeout: None,
        scale: None,
    }
}

/// Value of a planner item's `<value>` field. The current EDT/Designer writers both
/// express the default item value as Undefined (`core:UndefinedValue` ⟷ `xsi:nil`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlannerItemValue {
    /// Undefined value (EDT `core:UndefinedValue`, Designer `xsi:nil="true"`).
    Undefined,
}

/// Border of a planner item or of the planner itself (EDT `core:BorderDef` ⟷ Designer
/// `v8ui:ControlBorderType` + `width` attribute).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlannerBorder {
    /// Border style literal (`Single`, `WithoutBorder`, …).
    pub style: String,
    /// Border width (EDT `<width>`, Designer `width` attribute).
    pub width: i64,
}

impl Default for PlannerBorder {
    fn default() -> Self {
        Self {
            style: "Single".to_string(),
            width: 1,
        }
    }
}

/// Line of a time-scale level (EDT `<line><width><style></line>` ⟷ Designer
/// `<line width gap><v8ui:style><ChartLineType></v8ui:style></line>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlannerLine {
    /// Line style literal (`Solid`, …).
    pub style: String,
    /// Line width (EDT `<width>`, Designer `width` attribute).
    pub width: i64,
    /// Gap flag (Designer `gap` attribute; EDT has no counterpart, always `false`).
    pub gap: bool,
}

impl Default for PlannerLine {
    fn default() -> Self {
        Self {
            style: "Solid".to_string(),
            width: 1,
            gap: false,
        }
    }
}

/// One localized text: Designer `<v8:item><v8:lang>/<v8:content></v8:item>` ⟷
/// EDT `<key>/<value>` pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannerLocalizedText {
    /// Language code (`#` for the neutral language, `ru`, …).
    pub lang: Lang,
    /// Localized content text.
    pub text: String,
}

/// One level of the planner time scale (EDT `<levels>` block ⟷ Designer `<level>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlannerTimeScaleLevel {
    /// Scale measure literal (`Hour`, `Day`, `Month`, …).
    pub measure: String,
    /// Scale interval.
    pub interval: i64,
    /// Whether the level is shown.
    pub show: bool,
    /// Level line.
    pub line: PlannerLine,
    /// Scale color (Designer `scaleColor`; `auto` in the whole witness).
    pub scale_color: String,
    /// Day format rule literal (`MonthDayWeekDay`, …).
    pub day_format_rule: String,
    /// Level text formats in source order.
    pub formats: Vec<PlannerLocalizedText>,
    /// Labels ticks (Designer `<labels><ticks>`); EDT `<labels/>` is empty.
    pub label_ticks: i64,
    /// Level background color (Designer only; `auto`).
    pub back_color: String,
    /// Level text color (Designer only; `auto`).
    pub text_color: String,
    /// Whether periodic labels are shown.
    pub show_periodical_labels: bool,
}

impl Default for PlannerTimeScaleLevel {
    fn default() -> Self {
        Self {
            measure: "Hour".to_string(),
            interval: 1,
            show: true,
            line: PlannerLine::default(),
            scale_color: "auto".to_string(),
            day_format_rule: "MonthDayWeekDay".to_string(),
            formats: Vec::new(),
            label_ticks: 0,
            back_color: "auto".to_string(),
            text_color: "auto".to_string(),
            show_periodical_labels: true,
        }
    }
}

/// Planner time scale (EDT `<timeScale>` ⟷ Designer `<pl:timeScale>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlannerTimeScale {
    /// Placement literal (`Left`, `Top`; the witnessed default is `Top`).
    pub placement: String,
    /// Ordered levels.
    pub levels: Vec<PlannerTimeScaleLevel>,
    /// Whether the scale is transparent (Designer only; `false`).
    pub transparent: bool,
    /// Scale background color (Designer only; `auto`).
    pub back_color: String,
    /// Scale text color (Designer only; `auto`).
    pub text_color: String,
    /// Currently selected level index (Designer only; `0`).
    pub current_level: i64,
}

impl Default for PlannerTimeScale {
    fn default() -> Self {
        Self {
            placement: "Top".to_string(),
            levels: Vec::new(),
            transparent: false,
            back_color: "auto".to_string(),
            text_color: "auto".to_string(),
            current_level: 0,
        }
    }
}

/// One representation period (EDT `<periods>` block ⟷ Designer `<pl:period>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlannerPeriod {
    /// Period begin timestamp (lexical, `0001-01-01T00:00:00` when unset).
    pub begin: String,
    /// Period end timestamp.
    pub end: String,
}

impl Default for PlannerPeriod {
    fn default() -> Self {
        Self {
            begin: "0001-01-01T00:00:00".to_string(),
            end: "0001-01-01T00:00:00".to_string(),
        }
    }
}

/// One planner item (EDT `<items>` block ⟷ Designer `<pl:item>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlannerItem {
    /// Item value (Undefined only in the witnessed model).
    pub value: PlannerItemValue,
    /// Display text.
    pub text: String,
    /// Tooltip (empty in the witnessed model; Designer emits the empty element).
    pub tooltip: String,
    /// Item begin timestamp.
    pub begin: String,
    /// Item end timestamp.
    pub end: String,
    /// Border color (`auto` in the witnessed model).
    pub border_color: String,
    /// Background color (`auto` in the witnessed model).
    pub back_color: String,
    /// Text color (`auto` in the witnessed model).
    pub text_color: String,
    /// Item font.
    pub font: crate::ir::FontRef,
    /// Dimension values (empty in the witnessed model).
    pub dimension_values: Vec<String>,
    /// Replacement date timestamp.
    pub replacement_date: String,
    /// Deleted flag (Designer only; `false`).
    pub deleted: bool,
    /// Item identity UUID.
    pub id: String,
    /// Formatted-text flag (Designer only; `false`).
    pub text_formatted: bool,
    /// Item border.
    pub border: PlannerBorder,
    /// Edit mode literal (Designer only; `EnableEdit`).
    pub edit_mode: String,
}

impl Default for PlannerItem {
    fn default() -> Self {
        Self {
            value: PlannerItemValue::Undefined,
            text: String::new(),
            tooltip: String::new(),
            begin: "0001-01-01T00:00:00".to_string(),
            end: "0001-01-01T00:00:00".to_string(),
            border_color: "auto".to_string(),
            back_color: "auto".to_string(),
            text_color: "auto".to_string(),
            font: auto_font(),
            dimension_values: Vec::new(),
            replacement_date: "0001-01-01T00:00:00".to_string(),
            deleted: false,
            id: String::new(),
            text_formatted: false,
            border: PlannerBorder::default(),
            edit_mode: "EnableEdit".to_string(),
        }
    }
}

/// Planner settings of a form data attribute (planner value type).
///
/// The dense canonical model: defaults are the current-EDT sparse omissions, and the
/// Designer writer emits the corresponding explicit values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PlannerSettings {
    /// Ordered planner items.
    pub items: Vec<PlannerItem>,
    /// Align item boundaries by time scale (EDT `alignItemBoundariesByTimeScale` /
    /// Designer `alignElementsOfTimeScale`).
    pub align_item_boundaries_by_time_scale: bool,
    /// Show wrapped headers (EDT `showWrappedHeaders` / Designer `displayWrapHeaders`).
    pub show_wrapped_headers: bool,
    /// Show wrapped time-scale headers (EDT `showWrappedTimeScaleHeaders` /
    /// Designer `displayTimeScaleWrapHeaders`).
    pub show_wrapped_time_scale_headers: bool,
    /// Show the current date (EDT `showCurrentDate` / Designer `displayCurrentDate`).
    pub show_current_date: bool,
    /// Wrapped time-scale header formats (EDT `wrappedTimeScaleHeaderFormat` /
    /// Designer `timeScaleWrapHeadersFormat`).
    pub wrapped_time_scale_header_format: Vec<PlannerLocalizedText>,
    /// Periodic variant repetition.
    pub periodic_variant_repetition: i64,
    /// Periodic variant unit literal (`Day`, `Month`, …).
    pub periodic_variant_unit: String,
    /// Planner border.
    pub border: PlannerBorder,
    /// Border color (`auto` in the witnessed model).
    pub border_color: String,
    /// Background color (`auto` in the witnessed model).
    pub back_color: String,
    /// Text color (`auto` or `style:X` in the witnessed model).
    pub text_color: String,
    /// Line color (`auto` in the witnessed model).
    pub line_color: String,
    /// Planner font.
    pub font: crate::ir::FontRef,
    /// Begin of the representation period timestamp.
    pub begin_of_representation_period: String,
    /// End of the representation period timestamp.
    pub end_of_representation_period: String,
    /// Items time representation literal (`DontDisplay` default, `BeginTime`, …).
    pub items_time_representation: String,
    /// Time scale.
    pub time_scale: PlannerTimeScale,
    /// Representation periods in source order.
    pub periods: Vec<PlannerPeriod>,
    /// Items behavior when space is insufficient (`CollapseItems` default,
    /// `ShowAllItems`, …).
    pub items_behavior_when_space_insufficient: String,
    /// Automatic minimum column width.
    pub auto_min_column_width: bool,
    /// Automatic minimum row height.
    pub auto_min_row_height: bool,
    /// Minimum column width.
    pub min_column_width: i64,
    /// Minimum row height.
    pub min_row_height: i64,
    /// Fixed dimensions header mode (`auto` default, `false`, `true`).
    pub fix_dimensions_header: String,
    /// Fixed time-scale header mode (`auto` default, `false`, `true`).
    pub fix_time_scale_header: String,
    /// New items text type literal (`String` default).
    pub new_items_text_type: String,
}

impl Default for PlannerSettings {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            align_item_boundaries_by_time_scale: false,
            show_wrapped_headers: false,
            show_wrapped_time_scale_headers: false,
            show_current_date: false,
            wrapped_time_scale_header_format: Vec::new(),
            periodic_variant_repetition: 1,
            periodic_variant_unit: "Day".to_string(),
            border: PlannerBorder::default(),
            border_color: "auto".to_string(),
            back_color: "auto".to_string(),
            text_color: "auto".to_string(),
            line_color: "auto".to_string(),
            font: auto_font(),
            begin_of_representation_period: "0001-01-01T00:00:00".to_string(),
            end_of_representation_period: "0001-01-01T00:00:00".to_string(),
            items_time_representation: "DontDisplay".to_string(),
            time_scale: PlannerTimeScale::default(),
            periods: Vec::new(),
            items_behavior_when_space_insufficient: "CollapseItems".to_string(),
            auto_min_column_width: true,
            auto_min_row_height: true,
            min_column_width: 0,
            min_row_height: 0,
            fix_dimensions_header: "auto".to_string(),
            fix_time_scale_header: "auto".to_string(),
            new_items_text_type: "String".to_string(),
        }
    }
}
