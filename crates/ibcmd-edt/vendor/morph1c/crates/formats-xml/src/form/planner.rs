//! PLANNER · typed settings of a planner data attribute.
//!
//! Two serializations of the same dense model ([`PlannerSettings`]):
//!
//! * EDT sidecar `Attributes/<attr>/ExtInfo/PlannerSettings.pnrs` — sparse XML
//!   (ns `http://g5.1c.ru/v8/dt/planner/model`, root `<planner:PlannerSettings>`,
//!   CRLF, two-space indent). Default-valued fields are omitted; the witnessed
//!   shapes are model field ranks in the installed-EDT 2026.2 writer.
//! * Designer inline `<Settings xmlns:pl="http://v8.1c.ru/8.3/data/planner"
//!   xsi:type="pl:Planner">` inside the attribute's `<Attribute>` — dense XML
//!   (every field emitted, chart-namespace children declare the chart namespace
//!   inline, localized texts are `v8:item` pairs).
//!
//! Both readers fail closed (§1.0): every element/attribute/text is either
//! consumed into the typed model or an error — no passthrough and no silent
//! default for an unknown node. Both writers regenerate their own dialect from
//! the model (never echo source bytes).

use super::read::{claim_root_ns, unclaimed_labels};
use super::{CORE_NS_URI, FORM_DECL, FormError, XSI_NS_URI, edt_envelope};
use crate::descriptor::Element;
use crate::emit::{OutElement, render};
use crate::{EolStyle, parse};
use morph1c_core::ir::FontRef;
use morph1c_core::ir::form::{
    PlannerBorder, PlannerItem, PlannerItemValue, PlannerLine, PlannerLocalizedText,
    PlannerPeriod, PlannerSettings, PlannerTimeScale, PlannerTimeScaleLevel,
};

/// URI of the EDT planner model namespace (root `<planner:PlannerSettings>`).
const EDT_PLANNER_NS_URI: &str = "http://g5.1c.ru/v8/dt/planner/model";
/// URI of the Designer planner type namespace (inline `xmlns:pl`).
const DESIGNER_PLANNER_NS_URI: &str = "http://v8.1c.ru/8.3/data/planner";
/// URI of the Designer chart namespace (inline `xmlns` on time-scale children).
const CHART_NS_URI: &str = "http://v8.1c.ru/8.2/data/chart";

/// Exact EDT sidecar root namespace block and order (witnessed on all six files).
const EDT_PLANNER_ROOT_NS: &[(&str, &str)] = &[
    ("xmlns:xsi", XSI_NS_URI),
    ("xmlns:core", CORE_NS_URI),
    ("xmlns:planner", EDT_PLANNER_NS_URI),
];

fn frame(msg: impl Into<String>) -> FormError {
    FormError::Frame(msg.into())
}

fn parse_int(text: &str, path: &str) -> Result<i64, FormError> {
    text.parse::<i64>()
        .map_err(|e| frame(format!("planner {path}: bad integer {text:?}: {e} (§1.0)")))
}

fn parse_bool(text: &str, path: &str) -> Result<bool, FormError> {
    match text {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(frame(format!(
            "planner {path}: bad bool text {other:?} (§1.0)"
        ))),
    }
}

/// Claim an element and require it to be a text-only leaf; unknown attributes are
/// rejected, the text is returned.
fn leaf(el: &Element, path: &str) -> Result<String, FormError> {
    el.claim_with_text();
    if !el.children.is_empty() {
        return Err(frame(format!(
            "planner {path}: <{}> must be a leaf (§1.0)",
            el.local
        )));
    }
    expect_attrs_claimed(el, path)?;
    Ok(el.text.clone())
}

/// Claim an element and require it to be empty (no text, no children).
fn empty_leaf(el: &Element, path: &str) -> Result<(), FormError> {
    el.claim();
    if !el.children.is_empty() || !el.text.is_empty() {
        return Err(frame(format!(
            "planner {path}: <{}> must be empty (§1.0)",
            el.local
        )));
    }
    expect_attrs_claimed(el, path)?;
    Ok(())
}

fn expect_attrs_claimed(el: &Element, path: &str) -> Result<(), FormError> {
    for a in &el.attrs {
        if !a.claimed.get() {
            return Err(frame(format!(
                "planner {path}: unknown attribute {}={:?} on <{}> (§1.0)",
                a.name, a.value, el.local
            )));
        }
    }
    Ok(())
}

/// Claim an attribute and require its exact value.
fn claim_attr_eq(el: &Element, name: &str, want: &str, path: &str) -> Result<(), FormError> {
    let a = el
        .attr(name)
        .ok_or_else(|| frame(format!("planner {path}: <{}> lacks @{name} (§1.0)", el.local)))?;
    if a.value != want {
        return Err(frame(format!(
            "planner {path}: <{}> @{name}={:?}, want {want:?} (§1.0)",
            el.local, a.value
        )));
    }
    a.claimed.set(true);
    Ok(())
}

/// Required child element `local` (unprefixed) of `parent`; the child is claimed.
fn child<'a>(parent: &'a Element, local: &str, path: &str) -> Result<&'a Element, FormError> {
    parent
        .children
        .iter()
        .find(|c| c.prefix.is_empty() && c.local == local)
        .ok_or_else(|| frame(format!("planner {path}: missing <{local}> (§1.0)")))
}

/// Forbid any child element not in the allowed unprefixed set.
fn expect_only_children(el: &Element, allowed: &[&str], path: &str) -> Result<(), FormError> {
    for c in &el.children {
        if !c.prefix.is_empty() || !allowed.contains(&c.local.as_str()) {
            return Err(frame(format!(
                "planner {path}: unexpected child <{}:{}> (§1.0)",
                c.prefix, c.local
            )));
        }
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────────────────
// DESIGNER: DENSE INLINE `<Settings xsi:type="pl:Planner">`
// ─────────────────────────────────────────────────────────────────────────────────────────

/// Read the Designer inline `<Settings xmlns:pl=… xsi:type="pl:Planner">` element.
///
/// The whole subtree is claimed; the dispatcher's form-wide totality check then
/// proves the document has no unconsumed planner fragment (§1.0).
pub fn read_designer_planner_settings(s: &Element) -> Result<PlannerSettings, FormError> {
    s.claim();
    claim_attr_eq(s, "xsi:type", "pl:Planner", "<Settings>")?;
    let ns = s
        .attr("xmlns:pl")
        .ok_or_else(|| frame("planner <Settings>: missing xmlns:pl (§1.0)"))?;
    if ns.value != DESIGNER_PLANNER_NS_URI {
        return Err(frame(format!(
            "planner <Settings>: xmlns:pl={:?}, want {DESIGNER_PLANNER_NS_URI:?} (§1.0)",
            ns.value
        )));
    }
    ns.claimed.set(true);
    expect_attrs_claimed(s, "<Settings>")?;

    let mut out = PlannerSettings::default();
    let mut seen: Vec<&str> = Vec::new();
    for el in &s.children {
        if el.prefix != "pl" {
            return Err(frame(format!(
                "planner <Settings>: unexpected child <{}:{}> (§1.0)",
                el.prefix, el.local
            )));
        }
        let name = el.local.as_str();
        let repeatable = matches!(name, "item" | "period");
        if seen.contains(&name) && !repeatable {
            return Err(frame(format!(
                "planner <Settings>: field <pl:{name}> repeats (§1.0)"
            )));
        }
        seen.push(name);
        match name {
            "item" => out.items.push(d_read_item(el)?),
            "period" => {
                el.claim();
                let begin = el
                    .children
                    .iter()
                    .find(|c| c.prefix == "pl" && c.local == "begin")
                    .ok_or_else(|| frame("planner period: missing <pl:begin> (§1.0)"))?;
                let end = el
                    .children
                    .iter()
                    .find(|c| c.prefix == "pl" && c.local == "end")
                    .ok_or_else(|| frame("planner period: missing <pl:end> (§1.0)"))?;
                out.periods.push(PlannerPeriod {
                    begin: leaf(begin, "period.begin")?,
                    end: leaf(end, "period.end")?,
                });
                if el.children.len() != 2 {
                    return Err(frame("planner period: unexpected children (§1.0)"));
                }
                expect_attrs_claimed(el, "period")?;
            }
            "borderColor" => out.border_color = d_read_color(el, "borderColor")?,
            "backColor" => out.back_color = d_read_color(el, "backColor")?,
            "textColor" => out.text_color = d_read_color(el, "textColor")?,
            "lineColor" => out.line_color = d_read_color(el, "lineColor")?,
            "font" => out.font = super::read::read_designer_font(el)?,
            "beginOfRepresentationPeriod" => {
                out.begin_of_representation_period = leaf(el, "beginOfRepresentationPeriod")?
            }
            "endOfRepresentationPeriod" => {
                out.end_of_representation_period = leaf(el, "endOfRepresentationPeriod")?
            }
            "alignElementsOfTimeScale" => {
                out.align_item_boundaries_by_time_scale = parse_bool(&leaf(el, name)?, name)?
            }
            "displayTimeScaleWrapHeaders" => {
                out.show_wrapped_time_scale_headers = parse_bool(&leaf(el, name)?, name)?
            }
            "displayWrapHeaders" => {
                out.show_wrapped_headers = parse_bool(&leaf(el, name)?, name)?
            }
            "timeScaleWrapHeadersFormat" => {
                out.wrapped_time_scale_header_format = d_read_localized(el, name)?
            }
            "periodicVariantUnit" => out.periodic_variant_unit = leaf(el, name)?,
            "periodicVariantRepetition" => {
                out.periodic_variant_repetition = parse_int(&leaf(el, name)?, name)?
            }
            "timeScaleWrapBeginIndent" => {
                parse_int(&leaf(el, name)?, name)?;
            }
            "timeScaleWrapEndIndent" => {
                parse_int(&leaf(el, name)?, name)?;
            }
            "timeScale" => out.time_scale = d_read_time_scale(el)?,
            "displayCurrentDate" => out.show_current_date = parse_bool(&leaf(el, name)?, name)?,
            "itemsTimeRepresentation" => out.items_time_representation = leaf(el, name)?,
            "itemsBehaviorWhenSpaceInsufficient" => {
                out.items_behavior_when_space_insufficient = leaf(el, name)?
            }
            "autoMinColumnWidth" => {
                out.auto_min_column_width = parse_bool(&leaf(el, name)?, name)?
            }
            "autoMinRowHeight" => out.auto_min_row_height = parse_bool(&leaf(el, name)?, name)?,
            "minColumnWidth" => out.min_column_width = parse_int(&leaf(el, name)?, name)?,
            "minRowHeight" => out.min_row_height = parse_int(&leaf(el, name)?, name)?,
            "fixDimensionsHeader" => out.fix_dimensions_header = leaf(el, name)?,
            "fixTimeScaleHeader" => out.fix_time_scale_header = leaf(el, name)?,
            "border" => out.border = d_read_border(el, "border")?,
            "newItemsTextType" => out.new_items_text_type = leaf(el, name)?,
            other => {
                return Err(frame(format!(
                    "planner <Settings>: unmodeled field <pl:{other}> (§1.0)"
                )));
            }
        }
    }
    Ok(out)
}

fn d_read_color(el: &Element, path: &str) -> Result<String, FormError> {
    let text = leaf(el, path)?;
    if text == "auto" {
        return Ok(text);
    }
    super::color_from_designer(&text, path)
}

fn d_read_item(el: &Element) -> Result<PlannerItem, FormError> {
    el.claim();
    let mut out = PlannerItem::default();
    let mut seen: Vec<&str> = Vec::new();
    for c in &el.children {
        if c.prefix != "pl" {
            return Err(frame(format!(
                "planner item: unexpected child <{}:{}> (§1.0)",
                c.prefix, c.local
            )));
        }
        let name = c.local.as_str();
        if seen.contains(&name) {
            return Err(frame(format!(
                "planner item: field <pl:{name}> repeats (§1.0)"
            )));
        }
        seen.push(name);
        match name {
            "value" => {
                c.claim();
                claim_attr_eq(c, "xsi:nil", "true", "item.value")?;
                if !c.children.is_empty() || !c.text.is_empty() {
                    return Err(frame("planner item.value: must be empty (§1.0)"));
                }
                expect_attrs_claimed(c, "item.value")?;
                out.value = PlannerItemValue::Undefined;
            }
            "text" => out.text = leaf(c, "item.text")?,
            "tooltip" => out.tooltip = leaf(c, "item.tooltip")?,
            "begin" => out.begin = leaf(c, "item.begin")?,
            "end" => out.end = leaf(c, "item.end")?,
            "borderColor" => out.border_color = d_read_color(c, "item.borderColor")?,
            "backColor" => out.back_color = d_read_color(c, "item.backColor")?,
            "textColor" => out.text_color = d_read_color(c, "item.textColor")?,
            "font" => out.font = super::read::read_designer_font(c)?,
            "dimensionValues" => empty_leaf(c, "item.dimensionValues")?,
            "replacementDate" => out.replacement_date = leaf(c, "item.replacementDate")?,
            "deleted" => out.deleted = parse_bool(&leaf(c, "item.deleted")?, "item.deleted")?,
            "id" => out.id = leaf(c, "item.id")?,
            "textFormatted" => {
                out.text_formatted = parse_bool(&leaf(c, "item.textFormatted")?, "item.textFormatted")?
            }
            "border" => out.border = d_read_border(c, "item.border")?,
            "editMode" => out.edit_mode = leaf(c, "item.editMode")?,
            other => {
                return Err(frame(format!(
                    "planner item: unmodeled field <pl:{other}> (§1.0)"
                )));
            }
        }
    }
    Ok(out)
}

/// Designer border: `<pl:border width="1"><v8ui:style xsi:type="v8ui:ControlBorderType">Single</v8ui:style></pl:border>`.
fn d_read_border(el: &Element, path: &str) -> Result<PlannerBorder, FormError> {
    el.claim();
    let width = match el.attr("width") {
        Some(a) => {
            a.claimed.set(true);
            parse_int(&a.value, path)?
        }
        None => 1,
    };
    let style_el = el
        .children
        .iter()
        .find(|c| c.prefix == "v8ui" && c.local == "style")
        .ok_or_else(|| frame(format!("planner {path}: missing <v8ui:style> (§1.0)")))?;
    style_el.claim();
    claim_attr_eq(style_el, "xsi:type", "v8ui:ControlBorderType", path)?;
    let style = leaf(style_el, path)?;
    if el.children.len() != 1 {
        return Err(frame(format!(
            "planner {path}: border must carry exactly one <v8ui:style> (§1.0)"
        )));
    }
    expect_attrs_claimed(el, path)?;
    Ok(PlannerBorder { style, width })
}

/// Designer `timeScaleWrapHeadersFormat`/`format`: `<v8:item><v8:lang>…</v8:lang><v8:content>…`.
fn d_read_localized(el: &Element, path: &str) -> Result<Vec<PlannerLocalizedText>, FormError> {
    el.claim();
    let mut out = Vec::new();
    for item in &el.children {
        if item.prefix != "v8" || item.local != "item" {
            return Err(frame(format!(
                "planner {path}: unexpected child <{}:{}> (§1.0)",
                item.prefix, item.local
            )));
        }
        item.claim();
        let lang_el = item
            .children
            .iter()
            .find(|c| c.prefix == "v8" && c.local == "lang")
            .ok_or_else(|| frame(format!("planner {path}: missing <v8:lang> (§1.0)")))?;
        let content_el = item
            .children
            .iter()
            .find(|c| c.prefix == "v8" && c.local == "content")
            .ok_or_else(|| frame(format!("planner {path}: missing <v8:content> (§1.0)")))?;
        if item.children.len() != 2 {
            return Err(frame(format!(
                "planner {path}: <v8:item> must carry lang+content only (§1.0)"
            )));
        }
        out.push(PlannerLocalizedText {
            lang: morph1c_core::ir::Lang(leaf(lang_el, path)?),
            text: leaf(content_el, path)?,
        });
        expect_attrs_claimed(item, path)?;
    }
    expect_attrs_claimed(el, path)?;
    Ok(out)
}

fn d_read_time_scale(el: &Element) -> Result<PlannerTimeScale, FormError> {
    el.claim();
    let mut out = PlannerTimeScale::default();
    let mut seen: Vec<&str> = Vec::new();
    for c in &el.children {
        let name = c.local.as_str();
        if c.prefix.is_empty() {
            // Every direct child of `<pl:timeScale>` outside `pl:` carries the inline
            // default chart namespace declaration.
            claim_attr_eq(c, "xmlns", CHART_NS_URI, "timeScale")?;
        } else {
            return Err(frame(format!(
                "planner timeScale: unexpected child <{}:{}> (§1.0)",
                c.prefix, c.local
            )));
        }
        let repeatable = name == "level";
        if seen.contains(&name) && !repeatable {
            return Err(frame(format!(
                "planner timeScale: field <{name}> repeats (§1.0)"
            )));
        }
        seen.push(name);
        match name {
            "placement" => out.placement = leaf(c, "timeScale.placement")?,
            "level" => out.levels.push(d_read_level(c)?),
            "transparent" => {
                out.transparent = parse_bool(&leaf(c, "timeScale.transparent")?, "transparent")?
            }
            "backColor" => out.back_color = d_read_color(c, "timeScale.backColor")?,
            "textColor" => out.text_color = d_read_color(c, "timeScale.textColor")?,
            "currentLevel" => {
                out.current_level = parse_int(&leaf(c, "timeScale.currentLevel")?, "currentLevel")?
            }
            other => {
                return Err(frame(format!(
                    "planner timeScale: unmodeled field <{other}> (§1.0)"
                )));
            }
        }
    }
    Ok(out)
}

fn d_read_level(el: &Element) -> Result<PlannerTimeScaleLevel, FormError> {
    el.claim();
    let mut out = PlannerTimeScaleLevel::default();
    let mut seen: Vec<&str> = Vec::new();
    for c in &el.children {
        if !c.prefix.is_empty() {
            return Err(frame(format!(
                "planner level: unexpected child <{}:{}> (§1.0)",
                c.prefix, c.local
            )));
        }
        let name = c.local.as_str();
        let repeatable = name == "format";
        if seen.contains(&name) && !repeatable {
            return Err(frame(format!(
                "planner level: field <{name}> repeats (§1.0)"
            )));
        }
        seen.push(name);
        match name {
            "measure" => out.measure = leaf(c, "level.measure")?,
            "interval" => out.interval = parse_int(&leaf(c, "level.interval")?, "level.interval")?,
            "show" => out.show = parse_bool(&leaf(c, "level.show")?, "level.show")?,
            "line" => out.line = d_read_line(c)?,
            "scaleColor" => out.scale_color = d_read_color(c, "level.scaleColor")?,
            "dayFormatRule" => out.day_format_rule = leaf(c, "level.dayFormatRule")?,
            "format" => out.formats.extend(d_read_localized(c, "level.format")?),
            "labels" => out.label_ticks = d_read_labels(c)?,
            "backColor" => out.back_color = d_read_color(c, "level.backColor")?,
            "textColor" => out.text_color = d_read_color(c, "level.textColor")?,
            "showPereodicalLabels" => {
                out.show_periodical_labels =
                    parse_bool(&leaf(c, "level.showPereodicalLabels")?, "showPereodicalLabels")?
            }
            other => {
                return Err(frame(format!(
                    "planner level: unmodeled field <{other}> (§1.0)"
                )));
            }
        }
    }
    Ok(out)
}

fn d_read_line(el: &Element) -> Result<PlannerLine, FormError> {
    el.claim();
    let width = match el.attr("width") {
        Some(a) => {
            a.claimed.set(true);
            parse_int(&a.value, "level.line")?
        }
        None => 1,
    };
    let gap = match el.attr("gap") {
        Some(a) => {
            a.claimed.set(true);
            parse_bool(&a.value, "level.line.gap")?
        }
        None => false,
    };
    let style_el = el
        .children
        .iter()
        .find(|c| c.prefix == "v8ui" && c.local == "style")
        .ok_or_else(|| frame("planner level.line: missing <v8ui:style> (§1.0)"))?;
    style_el.claim();
    claim_attr_eq(style_el, "xsi:type", "v8ui:ChartLineType", "level.line")?;
    let style = leaf(style_el, "level.line")?;
    if el.children.len() != 1 {
        return Err(frame(
            "planner level.line: must carry exactly one <v8ui:style> (§1.0)",
        ));
    }
    expect_attrs_claimed(el, "level.line")?;
    Ok(PlannerLine { style, width, gap })
}

fn d_read_labels(el: &Element) -> Result<i64, FormError> {
    el.claim();
    let ticks = match el.children.as_slice() {
        [] => 0,
        _ => {
            let ticks_el = child(el, "ticks", "level.labels")?;
            let v = parse_int(&leaf(ticks_el, "level.labels.ticks")?, "level.labels.ticks")?;
            expect_only_children(el, &["ticks"], "level.labels")?;
            v
        }
    };
    expect_attrs_claimed(el, "level.labels")?;
    Ok(ticks)
}

// ─────────────────────────────────────────────────────────────────────────────────────────
// DESIGNER: DENSE WRITE
// ─────────────────────────────────────────────────────────────────────────────────────────

/// Build the Designer inline `<Settings xmlns:pl=… xsi:type="pl:Planner">` element.
///
/// The emitted shape is the dense current-EDT Designer export: every model field is
/// written in the witnessed rank order, with the chart namespace declared inline on
/// each time-scale child.
pub fn write_designer_planner_settings(ps: &PlannerSettings) -> Result<OutElement, FormError> {
    let mut s = OutElement::branch("", "Settings")
        .attr("xmlns:pl", DESIGNER_PLANNER_NS_URI)
        .attr("xsi:type", "pl:Planner");
    for item in &ps.items {
        s.push(d_write_item(item)?);
    }
    s.push(d_color("borderColor", &ps.border_color)?);
    s.push(d_color("backColor", &ps.back_color)?);
    s.push(d_color("textColor", &ps.text_color)?);
    s.push(d_color("lineColor", &ps.line_color)?);
    s.push(d_font("font", &ps.font));
    s.push(OutElement::leaf(
        "pl",
        "beginOfRepresentationPeriod",
        ps.begin_of_representation_period.clone(),
    ));
    s.push(OutElement::leaf(
        "pl",
        "endOfRepresentationPeriod",
        ps.end_of_representation_period.clone(),
    ));
    s.push(pl_bool(
        "alignElementsOfTimeScale",
        ps.align_item_boundaries_by_time_scale,
    ));
    s.push(pl_bool(
        "displayTimeScaleWrapHeaders",
        ps.show_wrapped_time_scale_headers,
    ));
    s.push(pl_bool("displayWrapHeaders", ps.show_wrapped_headers));
    s.push(d_write_localized(
        "pl",
        "timeScaleWrapHeadersFormat",
        &ps.wrapped_time_scale_header_format,
    ));
    s.push(OutElement::leaf(
        "pl",
        "periodicVariantUnit",
        ps.periodic_variant_unit.clone(),
    ));
    s.push(OutElement::leaf(
        "pl",
        "periodicVariantRepetition",
        ps.periodic_variant_repetition.to_string(),
    ));
    s.push(OutElement::leaf("pl", "timeScaleWrapBeginIndent", "0"));
    s.push(OutElement::leaf("pl", "timeScaleWrapEndIndent", "0"));
    s.push(d_write_time_scale(&ps.time_scale)?);
    for period in &ps.periods {
        let mut p = OutElement::branch("pl", "period");
        p.push(OutElement::leaf("pl", "begin", period.begin.clone()));
        p.push(OutElement::leaf("pl", "end", period.end.clone()));
        s.push(p);
    }
    s.push(pl_bool("displayCurrentDate", ps.show_current_date));
    s.push(OutElement::leaf(
        "pl",
        "itemsTimeRepresentation",
        ps.items_time_representation.clone(),
    ));
    s.push(OutElement::leaf(
        "pl",
        "itemsBehaviorWhenSpaceInsufficient",
        ps.items_behavior_when_space_insufficient.clone(),
    ));
    s.push(pl_bool("autoMinColumnWidth", ps.auto_min_column_width));
    s.push(pl_bool("autoMinRowHeight", ps.auto_min_row_height));
    s.push(OutElement::leaf(
        "pl",
        "minColumnWidth",
        ps.min_column_width.to_string(),
    ));
    s.push(OutElement::leaf(
        "pl",
        "minRowHeight",
        ps.min_row_height.to_string(),
    ));
    s.push(OutElement::leaf(
        "pl",
        "fixDimensionsHeader",
        ps.fix_dimensions_header.clone(),
    ));
    s.push(OutElement::leaf(
        "pl",
        "fixTimeScaleHeader",
        ps.fix_time_scale_header.clone(),
    ));
    s.push(d_write_border(&ps.border));
    s.push(OutElement::leaf(
        "pl",
        "newItemsTextType",
        ps.new_items_text_type.clone(),
    ));
    Ok(s)
}

fn pl_bool(local: &str, value: bool) -> OutElement {
    OutElement::leaf("pl", local, if value { "true" } else { "false" })
}

fn d_color(local: &str, canon: &str) -> Result<OutElement, FormError> {
    let text = if canon == "auto" {
        "auto".to_string()
    } else {
        super::color_to_designer(canon, local)?
    };
    Ok(OutElement::leaf("pl", local, text))
}

fn d_font(local: &str, font: &FontRef) -> OutElement {
    let mut el = super::write::designer_font_named(local, font);
    el.prefix = "pl".to_string();
    el
}

fn d_write_border(border: &PlannerBorder) -> OutElement {
    let mut b = OutElement::branch("pl", "border").attr("width", border.width.to_string());
    b.push(
        OutElement::leaf("v8ui", "style", border.style.clone())
            .attr("xsi:type", "v8ui:ControlBorderType"),
    );
    b
}

fn d_write_localized(prefix: &str, local: &str, entries: &[PlannerLocalizedText]) -> OutElement {
    if entries.is_empty() {
        return OutElement::self_closing(prefix, local);
    }
    let mut el = OutElement::branch(prefix, local);
    for entry in entries {
        let mut item = OutElement::branch("v8", "item");
        item.push(OutElement::leaf("v8", "lang", entry.lang.0.clone()));
        item.push(OutElement::leaf("v8", "content", entry.text.clone()));
        el.push(item);
    }
    el
}

fn d_write_item(item: &PlannerItem) -> Result<OutElement, FormError> {
    let mut el = OutElement::branch("pl", "item");
    el.push(OutElement::self_closing("pl", "value").attr("xsi:nil", "true"));
    el.push(OutElement::leaf("pl", "text", item.text.clone()));
    el.push(OutElement::self_closing("pl", "tooltip"));
    el.push(OutElement::leaf("pl", "begin", item.begin.clone()));
    el.push(OutElement::leaf("pl", "end", item.end.clone()));
    el.push(d_color("borderColor", &item.border_color)?);
    el.push(d_color("backColor", &item.back_color)?);
    el.push(d_color("textColor", &item.text_color)?);
    el.push(d_font("font", &item.font));
    el.push(OutElement::self_closing("pl", "dimensionValues"));
    el.push(OutElement::leaf("pl", "replacementDate", item.replacement_date.clone()));
    el.push(pl_bool("deleted", item.deleted));
    el.push(OutElement::leaf("pl", "id", item.id.clone()));
    el.push(pl_bool("textFormatted", item.text_formatted));
    el.push(d_write_border(&item.border));
    el.push(OutElement::leaf("pl", "editMode", item.edit_mode.clone()));
    Ok(el)
}

fn d_write_time_scale(ts: &PlannerTimeScale) -> Result<OutElement, FormError> {
    let mut el = OutElement::branch("pl", "timeScale");
    el.push(
        OutElement::leaf("", "placement", ts.placement.clone()).attr("xmlns", CHART_NS_URI),
    );
    for level in &ts.levels {
        el.push(d_write_level(level)?);
    }
    el.push(
        OutElement::leaf("", "transparent", if ts.transparent { "true" } else { "false" })
            .attr("xmlns", CHART_NS_URI),
    );
    el.push(
        OutElement::leaf("", "backColor", d_color_text(&ts.back_color)?)
            .attr("xmlns", CHART_NS_URI),
    );
    el.push(
        OutElement::leaf("", "textColor", d_color_text(&ts.text_color)?)
            .attr("xmlns", CHART_NS_URI),
    );
    el.push(
        OutElement::leaf("", "currentLevel", ts.current_level.to_string())
            .attr("xmlns", CHART_NS_URI),
    );
    Ok(el)
}

fn d_color_text(canon: &str) -> Result<String, FormError> {
    if canon == "auto" {
        Ok("auto".to_string())
    } else {
        super::color_to_designer(canon, "timeScale")
    }
}

fn d_write_level(level: &PlannerTimeScaleLevel) -> Result<OutElement, FormError> {
    let mut el = OutElement::branch("", "level").attr("xmlns", CHART_NS_URI);
    el.push(OutElement::leaf("", "measure", level.measure.clone()));
    el.push(OutElement::leaf("", "interval", level.interval.to_string()));
    el.push(OutElement::leaf("", "show", if level.show { "true" } else { "false" }));
    let mut line = OutElement::branch("", "line")
        .attr("width", level.line.width.to_string())
        .attr("gap", if level.line.gap { "true" } else { "false" });
    line.push(
        OutElement::leaf("v8ui", "style", level.line.style.clone())
            .attr("xsi:type", "v8ui:ChartLineType"),
    );
    el.push(line);
    el.push(OutElement::leaf("", "scaleColor", d_color_text(&level.scale_color)?));
    el.push(OutElement::leaf("", "dayFormatRule", level.day_format_rule.clone()));
    if !level.formats.is_empty() {
        el.push(d_write_localized("", "format", &level.formats));
    }
    let mut labels = OutElement::branch("", "labels");
    labels.push(OutElement::leaf("", "ticks", level.label_ticks.to_string()));
    el.push(labels);
    el.push(OutElement::leaf("", "backColor", d_color_text(&level.back_color)?));
    el.push(OutElement::leaf("", "textColor", d_color_text(&level.text_color)?));
    el.push(OutElement::leaf(
        "",
        "showPereodicalLabels",
        if level.show_periodical_labels {
            "true"
        } else {
            "false"
        },
    ));
    Ok(el)
}

// ─────────────────────────────────────────────────────────────────────────────────────────
// EDT: SPARSE SIDECAR `PlannerSettings.pnrs`
// ─────────────────────────────────────────────────────────────────────────────────────────

/// Read the EDT `PlannerSettings.pnrs` sidecar → dense [`PlannerSettings`].
///
/// The sidecar envelope is the EDT one (no BOM, CRLF, two-space indent, trailing
/// EOL); LF-framed extracts of the same document are accepted for witness fixtures.
/// Unknown nodes/attributes fail closed.
pub fn read_planner_sidecar(bytes: &[u8]) -> Result<PlannerSettings, FormError> {
    let d = parse(bytes)?;
    if d.bytes_env.bom {
        return Err(FormError::Envelope(
            "planner sidecar: unexpected BOM".into(),
        ));
    }
    if !matches!(d.bytes_env.eol, EolStyle::Crlf | EolStyle::Lf) {
        return Err(FormError::Envelope(
            "planner sidecar: unsupported line endings".into(),
        ));
    }
    match d.decl.as_deref() {
        Some(decl) if decl == FORM_DECL => {}
        other => {
            return Err(FormError::Envelope(format!(
                "planner sidecar: unexpected decl: {other:?}"
            )));
        }
    }
    let root = d.root;
    if root.prefix != "planner" || root.local != "PlannerSettings" {
        return Err(FormError::Envelope(format!(
            "planner sidecar: unexpected root <{}:{}>",
            root.prefix, root.local
        )));
    }
    root.claim();
    claim_root_ns(&root, EDT_PLANNER_ROOT_NS)?;
    expect_attrs_claimed(&root, "PlannerSettings")?;
    let mut out = PlannerSettings::default();
    for el in &root.children {
        if !el.prefix.is_empty() {
            return Err(frame(format!(
                "planner sidecar: unexpected child <{}:{}> (§1.0)",
                el.prefix, el.local
            )));
        }
        match el.local.as_str() {
            "items" => out.items.push(e_read_item(el)?),
            "alignItemBoundariesByTimeScale" => {
                out.align_item_boundaries_by_time_scale =
                    parse_bool(&leaf(el, "alignItemBoundariesByTimeScale")?, "align")?
            }
            "showWrappedHeaders" => {
                out.show_wrapped_headers = parse_bool(&leaf(el, "showWrappedHeaders")?, "show")?
            }
            "showWrappedTimeScaleHeaders" => {
                out.show_wrapped_time_scale_headers =
                    parse_bool(&leaf(el, "showWrappedTimeScaleHeaders")?, "show")?
            }
            "showCurrentDate" => {
                out.show_current_date = parse_bool(&leaf(el, "showCurrentDate")?, "show")?
            }
            "wrappedTimeScaleHeaderFormat" => out
                .wrapped_time_scale_header_format
                .push(e_read_localized_one(el, "wrappedTimeScaleHeaderFormat")?),
            "periodicVariantRepetition" => {
                out.periodic_variant_repetition =
                    parse_int(&leaf(el, "periodicVariantRepetition")?, "repetition")?
            }
            "periodicVariantUnit" => out.periodic_variant_unit = leaf(el, "periodicVariantUnit")?,
            "borderColor" => out.border_color = e_read_color(el, "borderColor")?,
            "backColor" => out.back_color = e_read_color(el, "backColor")?,
            "textColor" => out.text_color = e_read_color(el, "textColor")?,
            "lineColor" => out.line_color = e_read_color(el, "lineColor")?,
            "border" => out.border = e_read_border(el)?,
            "font" => out.font = super::read::read_edt_font(el)?,
            "beginOfRepresentationPeriod" => {
                out.begin_of_representation_period = leaf(el, "beginOfRepresentationPeriod")?
            }
            "endOfRepresentationPeriod" => {
                out.end_of_representation_period = leaf(el, "endOfRepresentationPeriod")?
            }
            "itemsTimeRepresentation" => out.items_time_representation = leaf(el, "itemsTimeRepresentation")?,
            "timeScale" => out.time_scale = e_read_time_scale(el)?,
            "periods" => {
                el.claim();
                out.periods.push(PlannerPeriod {
                    begin: leaf(child(el, "begin", "periods")?, "periods.begin")?,
                    end: leaf(child(el, "end", "periods")?, "periods.end")?,
                });
                expect_only_children(el, &["begin", "end"], "periods")?;
                expect_attrs_claimed(el, "periods")?;
            }
            "itemsBehaviorWhenSpaceInsufficient" => {
                out.items_behavior_when_space_insufficient =
                    leaf(el, "itemsBehaviorWhenSpaceInsufficient")?
            }
            "autoMinColumnWidth" => {
                out.auto_min_column_width = parse_bool(&leaf(el, "autoMinColumnWidth")?, "auto")?
            }
            "autoMinRowHeight" => {
                out.auto_min_row_height = parse_bool(&leaf(el, "autoMinRowHeight")?, "auto")?
            }
            "minColumnWidth" => out.min_column_width = parse_int(&leaf(el, "minColumnWidth")?, "min")?,
            "minRowHeight" => out.min_row_height = parse_int(&leaf(el, "minRowHeight")?, "min")?,
            "fixDimensionsHeader" => out.fix_dimensions_header = leaf(el, "fixDimensionsHeader")?,
            "fixTimeScaleHeader" => out.fix_time_scale_header = leaf(el, "fixTimeScaleHeader")?,
            "newItemsTextType" => out.new_items_text_type = leaf(el, "newItemsTextType")?,
            other => {
                return Err(frame(format!(
                    "planner sidecar: unmodeled field <{other}> (§1.0)"
                )));
            }
        }
    }
    let leftover = root.unclaimed_count();
    if leftover != 0 {
        return Err(frame(format!(
            "planner sidecar: {leftover} unconsumed node(s) (§1.0): {:?}",
            unclaimed_labels(&root)
        )));
    }
    Ok(out)
}

fn e_read_item(el: &Element) -> Result<PlannerItem, FormError> {
    el.claim();
    let mut out = PlannerItem::default();
    let mut seen: Vec<&str> = Vec::new();
    for c in &el.children {
        if !c.prefix.is_empty() {
            return Err(frame(format!(
                "planner sidecar items: unexpected child <{}:{}> (§1.0)",
                c.prefix, c.local
            )));
        }
        let name = c.local.as_str();
        if seen.contains(&name) {
            return Err(frame(format!(
                "planner sidecar items: field <{name}> repeats (§1.0)"
            )));
        }
        seen.push(name);
        match name {
            "value" => {
                c.claim();
                claim_attr_eq(c, "xsi:type", "core:UndefinedValue", "items.value")?;
                if !c.children.is_empty() || !c.text.is_empty() {
                    return Err(frame("planner items.value: must be empty (§1.0)"));
                }
                expect_attrs_claimed(c, "items.value")?;
                out.value = PlannerItemValue::Undefined;
            }
            "begin" => out.begin = leaf(c, "items.begin")?,
            "end" => out.end = leaf(c, "items.end")?,
            "text" => out.text = leaf(c, "items.text")?,
            "borderColor" => out.border_color = e_read_color(c, "items.borderColor")?,
            "backColor" => out.back_color = e_read_color(c, "items.backColor")?,
            "textColor" => out.text_color = e_read_color(c, "items.textColor")?,
            "border" => out.border = e_read_border(c)?,
            "font" => out.font = super::read::read_edt_font(c)?,
            "replacementDate" => out.replacement_date = leaf(c, "items.replacementDate")?,
            "itemId" => out.id = leaf(c, "items.itemId")?,
            other => {
                return Err(frame(format!(
                    "planner sidecar items: unmodeled field <{other}> (§1.0)"
                )));
            }
        }
    }
    Ok(out)
}

/// EDT border: `<border xsi:type="core:BorderDef"><style>Single</style><width>1</width></border>`.
fn e_read_border(el: &Element) -> Result<PlannerBorder, FormError> {
    el.claim();
    claim_attr_eq(el, "xsi:type", "core:BorderDef", "border")?;
    let style = leaf(child(el, "style", "border")?, "border.style")?;
    let width = match el.child("width").filter(|c| c.prefix.is_empty()) {
        Some(w) => parse_int(&leaf(w, "border.width")?, "border.width")?,
        None => 0,
    };
    expect_only_children(el, &["style", "width"], "border")?;
    expect_attrs_claimed(el, "border")?;
    Ok(PlannerBorder { style, width })
}

fn e_read_color(el: &Element, path: &str) -> Result<String, FormError> {
    match super::decode_edt_color(el, path)? {
        morph1c_core::ir::PropertyValue::Ref(canon) => Ok(canon),
        other => Err(frame(format!(
            "planner {path}: not a color value: {other:?} (§1.0)"
        ))),
    }
}

/// EDT localized pair: `<key>#</key><value>…</value>`, repeated per field.
fn e_read_localized_one(el: &Element, path: &str) -> Result<PlannerLocalizedText, FormError> {
    el.claim();
    let key = leaf(child(el, "key", path)?, "key")?;
    let value = leaf(child(el, "value", path)?, "value")?;
    expect_only_children(el, &["key", "value"], path)?;
    expect_attrs_claimed(el, path)?;
    Ok(PlannerLocalizedText {
        lang: morph1c_core::ir::Lang(key),
        text: value,
    })
}

fn e_read_time_scale(el: &Element) -> Result<PlannerTimeScale, FormError> {
    el.claim();
    let mut out = PlannerTimeScale::default();
    for c in &el.children {
        if !c.prefix.is_empty() {
            return Err(frame(format!(
                "planner sidecar timeScale: unexpected child <{}:{}> (§1.0)",
                c.prefix, c.local
            )));
        }
        match c.local.as_str() {
            "placement" => out.placement = leaf(c, "timeScale.placement")?,
            "levels" => out.levels.push(e_read_level(c)?),
            "transparent" => {
                out.transparent = parse_bool(&leaf(c, "timeScale.transparent")?, "transparent")?
            }
            "backColor" => out.back_color = e_read_color(c, "timeScale.backColor")?,
            "textColor" => out.text_color = e_read_color(c, "timeScale.textColor")?,
            "currentLevel" => {
                out.current_level = parse_int(&leaf(c, "timeScale.currentLevel")?, "currentLevel")?
            }
            other => {
                return Err(frame(format!(
                    "planner sidecar timeScale: unmodeled field <{other}> (§1.0)"
                )));
            }
        }
    }
    expect_attrs_claimed(el, "timeScale")?;
    Ok(out)
}

fn e_read_level(el: &Element) -> Result<PlannerTimeScaleLevel, FormError> {
    el.claim();
    let mut out = PlannerTimeScaleLevel::default();
    let mut seen: Vec<&str> = Vec::new();
    for c in &el.children {
        if !c.prefix.is_empty() {
            return Err(frame(format!(
                "planner sidecar levels: unexpected child <{}:{}> (§1.0)",
                c.prefix, c.local
            )));
        }
        let name = c.local.as_str();
        let repeatable = name == "format";
        if seen.contains(&name) && !repeatable {
            return Err(frame(format!(
                "planner sidecar levels: field <{name}> repeats (§1.0)"
            )));
        }
        seen.push(name);
        match name {
            "measure" => out.measure = leaf(c, "levels.measure")?,
            "interval" => out.interval = parse_int(&leaf(c, "levels.interval")?, "levels.interval")?,
            "show" => out.show = parse_bool(&leaf(c, "levels.show")?, "levels.show")?,
            "line" => out.line = e_read_line(c)?,
            "scaleColor" => out.scale_color = e_read_color(c, "levels.scaleColor")?,
            "dayFormatRule" => out.day_format_rule = leaf(c, "levels.dayFormatRule")?,
            "format" => out.formats.push(e_read_localized_one(c, "levels.format")?),
            "labels" => {
                empty_leaf(c, "levels.labels")?;
                out.label_ticks = 0;
            }
            "backColor" => out.back_color = e_read_color(c, "levels.backColor")?,
            "textColor" => out.text_color = e_read_color(c, "levels.textColor")?,
            "showPereodicalLabels" => {
                out.show_periodical_labels =
                    parse_bool(&leaf(c, "levels.showPereodicalLabels")?, "labels")?
            }
            other => {
                return Err(frame(format!(
                    "planner sidecar levels: unmodeled field <{other}> (§1.0)"
                )));
            }
        }
    }
    expect_attrs_claimed(el, "levels")?;
    Ok(out)
}

fn e_read_line(el: &Element) -> Result<PlannerLine, FormError> {
    el.claim();
    let width = leaf(child(el, "width", "line")?, "line.width")?;
    let style = leaf(child(el, "style", "line")?, "line.style")?;
    expect_only_children(el, &["width", "style"], "line")?;
    expect_attrs_claimed(el, "line")?;
    Ok(PlannerLine {
        style,
        width: parse_int(&width, "line.width")?,
        gap: false,
    })
}

/// Write the EDT `PlannerSettings.pnrs` sidecar (sparse current-EDT shape).
pub fn write_planner_sidecar(ps: &PlannerSettings) -> Result<Vec<u8>, FormError> {
    let mut root = OutElement::branch("planner", "PlannerSettings");
    for (name, uri) in EDT_PLANNER_ROOT_NS {
        root = root.attr(*name, *uri);
    }
    for item in &ps.items {
        let mut el = OutElement::branch("", "items");
        el.push(OutElement::self_closing("", "value").attr("xsi:type", "core:UndefinedValue"));
        el.push(OutElement::leaf("", "begin", item.begin.clone()));
        el.push(OutElement::leaf("", "end", item.end.clone()));
        el.push(OutElement::leaf("", "text", item.text.clone()));
        if item.border_color != "auto" {
            el.push(e_color("borderColor", &item.border_color)?);
        }
        if item.back_color != "auto" {
            el.push(e_color("backColor", &item.back_color)?);
        }
        if item.text_color != "auto" {
            el.push(e_color("textColor", &item.text_color)?);
        }
        el.push(e_write_border(&item.border)?);
        el.push(e_font(&item.font));
        el.push(OutElement::leaf(
            "",
            "replacementDate",
            item.replacement_date.clone(),
        ));
        el.push(OutElement::leaf("", "itemId", item.id.clone()));
        root.push(el);
    }
    if ps.align_item_boundaries_by_time_scale {
        root.push(OutElement::leaf(
            "",
            "alignItemBoundariesByTimeScale",
            "true",
        ));
    }
    if ps.show_wrapped_headers {
        root.push(OutElement::leaf("", "showWrappedHeaders", "true"));
    }
    if ps.show_wrapped_time_scale_headers {
        root.push(OutElement::leaf(
            "",
            "showWrappedTimeScaleHeaders",
            "true",
        ));
    }
    if ps.show_current_date {
        root.push(OutElement::leaf("", "showCurrentDate", "true"));
    }
    for entry in &ps.wrapped_time_scale_header_format {
        root.push(e_localized("wrappedTimeScaleHeaderFormat", entry));
    }
    root.push(OutElement::leaf(
        "",
        "periodicVariantRepetition",
        ps.periodic_variant_repetition.to_string(),
    ));
    root.push(OutElement::leaf(
        "",
        "periodicVariantUnit",
        ps.periodic_variant_unit.clone(),
    ));
    root.push(e_write_border(&ps.border)?);
    if ps.border_color != "auto" {
        root.push(e_color("borderColor", &ps.border_color)?);
    }
    if ps.back_color != "auto" {
        root.push(e_color("backColor", &ps.back_color)?);
    }
    if ps.text_color != "auto" {
        root.push(e_color("textColor", &ps.text_color)?);
    }
    if ps.line_color != "auto" {
        root.push(e_color("lineColor", &ps.line_color)?);
    }
    root.push(e_font(&ps.font));
    root.push(OutElement::leaf(
        "",
        "beginOfRepresentationPeriod",
        ps.begin_of_representation_period.clone(),
    ));
    root.push(OutElement::leaf(
        "",
        "endOfRepresentationPeriod",
        ps.end_of_representation_period.clone(),
    ));
    if ps.items_time_representation != "DontDisplay" {
        root.push(OutElement::leaf(
            "",
            "itemsTimeRepresentation",
            ps.items_time_representation.clone(),
        ));
    }
    root.push(e_write_time_scale(&ps.time_scale)?);
    for period in &ps.periods {
        let mut el = OutElement::branch("", "periods");
        el.push(OutElement::leaf("", "begin", period.begin.clone()));
        el.push(OutElement::leaf("", "end", period.end.clone()));
        root.push(el);
    }
    if ps.items_behavior_when_space_insufficient != "CollapseItems" {
        root.push(OutElement::leaf(
            "",
            "itemsBehaviorWhenSpaceInsufficient",
            ps.items_behavior_when_space_insufficient.clone(),
        ));
    }
    if !ps.auto_min_column_width {
        root.push(OutElement::leaf("", "autoMinColumnWidth", "false"));
    }
    if !ps.auto_min_row_height {
        root.push(OutElement::leaf("", "autoMinRowHeight", "false"));
    }
    if ps.min_column_width != 0 {
        root.push(OutElement::leaf(
            "",
            "minColumnWidth",
            ps.min_column_width.to_string(),
        ));
    }
    if ps.min_row_height != 0 {
        root.push(OutElement::leaf(
            "",
            "minRowHeight",
            ps.min_row_height.to_string(),
        ));
    }
    if ps.fix_dimensions_header != "auto" {
        root.push(OutElement::leaf(
            "",
            "fixDimensionsHeader",
            ps.fix_dimensions_header.clone(),
        ));
    }
    if ps.fix_time_scale_header != "auto" {
        root.push(OutElement::leaf(
            "",
            "fixTimeScaleHeader",
            ps.fix_time_scale_header.clone(),
        ));
    }
    if ps.new_items_text_type != "String" {
        root.push(OutElement::leaf(
            "",
            "newItemsTextType",
            ps.new_items_text_type.clone(),
        ));
    }
    Ok(render(&edt_envelope(), &root))
}

/// EDT planner fonts are emitted self-closing when they carry no override children
/// (the witnessed `<font xsi:type="core:AutoFont"/>`; the shared writer emits an empty
/// branch as `<font></font>`, which 1C does not write).
fn e_font(font: &FontRef) -> OutElement {
    let mut el = super::write::edt_font_named("font", font);
    if el.children.is_empty() {
        el.self_closing = true;
    }
    el
}

fn e_write_border(border: &PlannerBorder) -> Result<OutElement, FormError> {
    let mut el = OutElement::branch("", "border").attr("xsi:type", "core:BorderDef");
    el.push(OutElement::leaf("", "style", border.style.clone()));
    el.push(OutElement::leaf("", "width", border.width.to_string()));
    Ok(el)
}

fn e_color(local: &str, canon: &str) -> Result<OutElement, FormError> {
    super::render_edt_color(local, canon)
}

fn e_localized(local: &str, entry: &PlannerLocalizedText) -> OutElement {
    let mut el = OutElement::branch("", local);
    el.push(OutElement::leaf("", "key", entry.lang.0.clone()));
    el.push(OutElement::leaf("", "value", entry.text.clone()));
    el
}

fn e_write_time_scale(ts: &PlannerTimeScale) -> Result<OutElement, FormError> {
    let mut el = OutElement::branch("", "timeScale");
    if ts.placement != "Top" {
        el.push(OutElement::leaf("", "placement", ts.placement.clone()));
    }
    for level in &ts.levels {
        el.push(e_write_level(level)?);
    }
    if ts.transparent {
        return Err(frame(
            "planner sidecar: timeScale.transparent=true has no EDT spelling (§1.0)",
        ));
    }
    if ts.back_color != "auto" {
        el.push(e_color("backColor", &ts.back_color)?);
    }
    if ts.text_color != "auto" {
        el.push(e_color("textColor", &ts.text_color)?);
    }
    if ts.current_level != 0 {
        return Err(frame(
            "planner sidecar: timeScale.currentLevel has no EDT spelling (§1.0)",
        ));
    }
    Ok(el)
}

fn e_write_level(level: &PlannerTimeScaleLevel) -> Result<OutElement, FormError> {
    let mut el = OutElement::branch("", "levels");
    el.push(OutElement::leaf("", "measure", level.measure.clone()));
    el.push(OutElement::leaf("", "interval", level.interval.to_string()));
    el.push(OutElement::leaf(
        "",
        "show",
        if level.show { "true" } else { "false" },
    ));
    let mut line = OutElement::branch("", "line");
    line.push(OutElement::leaf("", "width", level.line.width.to_string()));
    line.push(OutElement::leaf("", "style", level.line.style.clone()));
    el.push(line);
    if level.scale_color != "auto" {
        return Err(frame(
            "planner sidecar: level.scaleColor has no EDT spelling (§1.0)",
        ));
    }
    el.push(OutElement::leaf("", "dayFormatRule", level.day_format_rule.clone()));
    for format in &level.formats {
        el.push(e_localized("format", format));
    }
    if level.label_ticks != 0 {
        return Err(frame(
            "planner sidecar: level.labels.ticks has no EDT spelling (§1.0)",
        ));
    }
    el.push(OutElement::self_closing("", "labels"));
    if level.back_color != "auto" || level.text_color != "auto" {
        return Err(frame(
            "planner sidecar: level colors have no EDT spelling (§1.0)",
        ));
    }
    el.push(OutElement::leaf(
        "",
        "showPereodicalLabels",
        if level.show_periodical_labels {
            "true"
        } else {
            "false"
        },
    ));
    Ok(el)
}
