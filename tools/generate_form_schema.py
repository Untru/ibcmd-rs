#!/usr/bin/env python3
"""Deterministically generate `crates/ibcmd-form-schema/src/oracle_schema.rs`
from the clean-room Phase 0 oracle matrix
`crates/ibcmd-schema/data/form-oracle-matrix-8.3.27-8.5.1-8.5.4.json`.

Usage:
  python tools/generate_form_schema.py          # regenerate Rust module
  python tools/generate_form_schema.py --check  # fail if out of date
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path
from typing import Any


TIER_ORDER = [
    ("8.3.27.2214", "V8_3_27"),
    ("8.5.1.1150", "V8_5_1"),
    ("8.5.4.2072", "V8_5_4"),
]

# Maps each concrete Designer XML tag -> (base_xcore_class, extinfo_xcore_class)
HOST_COMPOSITION: list[tuple[str, str | None, str | None]] = [
    ("Form", "Form", None),
    ("Table", "Table", None),
    ("Button", "Button", None),
    ("InputField", "FormField", "InputFieldExtInfo"),
    ("LabelField", "FormField", "LabelFieldExtInfo"),
    ("CheckBoxField", "FormField", "CheckBoxFieldExtInfo"),
    ("PictureField", "FormField", "ImageFieldExtInfo"),
    ("RadioButtonField", "FormField", "RadioButtonsFieldExtInfo"),
    ("CalendarField", "FormField", "CalendarFieldExtInfo"),
    ("PeriodField", "FormField", "PeriodFieldExtInfo"),
    ("ProgressBarField", "FormField", "ProgressBarFieldExtInfo"),
    ("TrackBarField", "FormField", "TrackBarFieldExtInfo"),
    ("ChartField", "FormField", "ChartFieldExtInfo"),
    ("GanttChartField", "FormField", "GanttChartFieldExtInfo"),
    ("DendrogramField", "FormField", "DendrogramFieldExtInfo"),
    ("SpreadSheetDocumentField", "FormField", "SpreadSheetDocFieldExtInfo"),
    ("HTMLDocumentField", "FormField", "HtmlFieldExtInfo"),
    ("GraphicalSchemaField", "FormField", "FlowchartFieldExtInfo"),
    ("GeographicalSchemaField", "FormField", "GeoSchemaFieldExtInfo"),
    ("FormattedDocumentField", "FormField", "FormattedDocFieldExtInfo"),
    ("TextDocumentField", "FormField", "TextDocFieldExtInfo"),
    ("PlannerField", "FormField", "PlannerFieldExtInfo"),
    ("PDFDocumentField", "FormField", "PDFDocumentFieldExtInfo"),
    ("RepresentableDocumentField", "FormField", None),
    ("UsualGroup", "FormGroup", "UsualGroupExtInfo"),
    ("Pages", "FormGroup", "PagesGroupExtInfo"),
    ("Page", "FormGroup", "PageGroupExtInfo"),
    ("ColumnGroup", "FormGroup", "ColumnGroupExtInfo"),
    ("ButtonGroup", "FormGroup", "ButtonGroupExtInfo"),
    ("CommandBar", "FormGroup", "CommandBarExtInfo"),
    ("Popup", "FormGroup", "PopupGroupExtInfo"),
    ("LabelDecoration", "Decoration", "LabelDecorationExtInfo"),
    ("PictureDecoration", "Decoration", "PictureDecorationExtInfo"),
    ("SearchStringAddition", "Addition", "SearchStringAdditionExtInfo"),
    ("ViewStatusAddition", "Addition", "ViewStatusAdditionExtInfo"),
    ("SearchControlAddition", "Addition", "SearchControlAdditionExtInfo"),
]


def rs_str(s: str) -> str:
    escaped = s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\r", "\\r")
    return f'"{escaped}"'


def parse_slot_path(path_str: str) -> tuple[list[int], bool]:
    is_len = path_str.endswith(".len")
    core = path_str[:-4] if is_len else path_str
    nums = [int(m) for m in re.findall(r"\[(\d+)\]", core)]
    return nums, is_len


def classify_value_kind(model_type: str) -> str:
    if model_type == "boolean":
        return "PropertyValueKind::Bool"
    if model_type in ("int", "Integer", "short", "long"):
        return "PropertyValueKind::Int"
    if model_type in ("double", "float", "BigDecimal"):
        return "PropertyValueKind::Float"
    if model_type == "String":
        return "PropertyValueKind::Str"
    if model_type in ("LocalString", "MultiLanguageString", "FormattedString"):
        return "PropertyValueKind::LocalizedText"
    if model_type in ("Color", "PlatformColor"):
        return "PropertyValueKind::Color"
    if model_type in ("Font", "PlatformFont", "PlatformFontRef"):
        return "PropertyValueKind::Font"
    if model_type in ("Border", "PlatformBorder"):
        return "PropertyValueKind::Border"
    if model_type in ("Picture", "PlatformPicture"):
        return "PropertyValueKind::Picture"
    return "PropertyValueKind::Enum"


def clean_probe_label(label: str) -> str:
    return label[5:] if label.startswith("enum_") else label


def format_usize_slice(nums: list[int]) -> str:
    return "&[" + ", ".join(str(x) for x in nums) + "]"


def build_tier_spec_data(rec: dict[str, Any]) -> dict[str, Any] | None:
    raw_paths: list[str] = rec.get("slotPaths", [])
    if not raw_paths:
        return None
    ctrl_by_path: dict[str, str] = rec.get("controlWireByPath", {})
    wire_by_path: dict[str, dict[str, str]] = rec.get("wireValuesByPath", {})
    obs_defs: list[str] = rec.get("observedDefaults", [])

    len_paths = [p for p in raw_paths if p.endswith(".len")]
    scalar_paths = [p for p in raw_paths if not p.endswith(".len")]

    if len_paths:
        nums, _ = parse_slot_path(len_paths[0])
        exp_vals = list(wire_by_path.get(len_paths[0], {}).values())
        exp_len = int(exp_vals[0]) if exp_vals and exp_vals[0].isdigit() else 0
        slot_access_rs = (
            f"SlotAccess::ExpandedList {{ path: {format_usize_slice(nums)}, expanded_len: {exp_len} }}"
        )
    elif len(scalar_paths) == 1:
        nums, _ = parse_slot_path(scalar_paths[0])
        slot_access_rs = f"SlotAccess::Path({format_usize_slice(nums)})"
    else:
        multi = ", ".join(format_usize_slice(parse_slot_path(p)[0]) for p in scalar_paths[:8])
        slot_access_rs = f"SlotAccess::MultiPath(&[{multi}])"

    ctrl_pairs: list[tuple[list[int], str]] = []
    for p_str in scalar_paths[:8]:
        if p_str in ctrl_by_path:
            nums, _ = parse_slot_path(p_str)
            ctrl_pairs.append((nums, ctrl_by_path[p_str]))

    default_xml = clean_probe_label(obs_defs[0]) if obs_defs else None

    probe_labels: list[str] = []
    for p_str in scalar_paths[:8]:
        for plab in wire_by_path.get(p_str, {}).keys():
            if plab not in probe_labels:
                probe_labels.append(plab)

    mappings: list[tuple[str, list[tuple[list[int], str]]]] = []
    for plab in probe_labels:
        xml_val = clean_probe_label(plab)
        pairs: list[tuple[list[int], str]] = []
        for p_str in scalar_paths[:8]:
            wval = wire_by_path.get(p_str, {}).get(plab)
            if wval is not None:
                nums, _ = parse_slot_path(p_str)
                pairs.append((nums, wval))
        if pairs:
            mappings.append((xml_val, pairs))

    return {
        "slot_access_rs": slot_access_rs,
        "default_xml": default_xml,
        "ctrl_pairs": ctrl_pairs,
        "mappings": mappings,
    }


def build_rust_source(matrix: dict[str, Any]) -> str:
    by_ver = {p["platform"]: p for p in matrix["platforms"]}

    lines: list[str] = [
        "// @generated by `tools/generate_form_schema.py` from",
        "// `crates/ibcmd-schema/data/form-oracle-matrix-8.3.27-8.5.1-8.5.4.json`.",
        "// Do not edit by hand; re-run `python tools/generate_form_schema.py`.",
        "",
        "//! Declarative versioned managed-form schemas generated from clean-room",
        "//! black-box `ibcmd.exe` oracle measurements across `8.3.27`, `8.5.1`, and `8.5.4`.",
        "",
        "/// Platform storage tier for declarative managed-form codecs.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]",
        "pub enum FormPlatformTier {",
        "    V8_3_27,",
        "    V8_5_1,",
        "    V8_5_4,",
        "}",
        "",
        "impl FormPlatformTier {",
        "    #[must_use]",
        "    pub const fn xml_version(self) -> &'static str {",
        "        match self {",
        '            Self::V8_3_27 => "2.20",',
        '            Self::V8_5_1 | Self::V8_5_4 => "2.21",',
        "        }",
        "    }",
        "",
        "    #[must_use]",
        "    pub const fn compatibility_mode(self) -> &'static str {",
        "        match self {",
        '            Self::V8_3_27 => "Version8_3_27",',
        '            Self::V8_5_1 => "Version8_5_1",',
        '            Self::V8_5_4 => "Version8_5_4",',
        "        }",
        "    }",
        "}",
        "",
        "/// Polymorphic `*ExtInfo` / options sub-bag position and revision.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct SubBagSpec {",
        "    pub slot: usize,",
        "    pub rev: u16,",
        "    pub len: usize,",
        "}",
        "",
        "/// Per-platform container revision and slot geometry.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct TierRevisionSpec {",
        "    pub tier: FormPlatformTier,",
        "    pub element_rev: u16,",
        "    pub element_slots: usize,",
        "    pub subbag: Option<SubBagSpec>,",
        "}",
        "",
        "/// Declarative metadata for one managed-form control kind.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct ControlKindSchema {",
        "    pub xml_tag: &'static str,",
        "    pub category: &'static str,",
        "    pub clsid: Option<&'static str>,",
        "    pub base_class: Option<&'static str>,",
        "    pub ext_info_class: Option<&'static str>,",
        "    pub min_tier: FormPlatformTier,",
        "    pub revisions: &'static [TierRevisionSpec],",
        "    pub canonical_xml_order: &'static [&'static str],",
        "}",
        "",
        "impl ControlKindSchema {",
        "    #[must_use]",
        "    pub fn revision_for(self, tier: FormPlatformTier) -> Option<&'static TierRevisionSpec> {",
        "        self.revisions.iter().find(|r| r.tier == tier)",
        "    }",
        "}",
        "",
        "/// Semantic value kind of a managed-form property.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub enum PropertyValueKind {",
        "    Bool,",
        "    Int,",
        "    Float,",
        "    Str,",
        "    LocalizedText,",
        "    Color,",
        "    Font,",
        "    Border,",
        "    Picture,",
        "    Enum,",
        "}",
        "",
        "/// Where a property lives inside a container or sub-bag brace record.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub enum SlotAccess {",
        "    /// Single fixed path (e.g. `&[13]` or `&[39, 59]`).",
        "    Path(&'static [usize]),",
        "    /// Collapsed `{0}` sub-bag that expands to `expanded_len` entries when non-default.",
        "    ExpandedList {",
        "        path: &'static [usize],",
        "        expanded_len: usize,",
        "    },",
        "    /// Multiple correlated wire paths updated together by one XML property.",
        "    MultiPath(&'static [&'static [usize]]),",
        "}",
        "",
        "/// One observed XML value mapped to its wire token(s) per path.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct WireMapping {",
        "    pub xml_value: &'static str,",
        "    pub wire_values: &'static [(&'static [usize], &'static str)],",
        "}",
        "",
        "/// Versioned wire layout of a property effective from `since_tier` upward.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct TierPropertySpec {",
        "    pub since_tier: FormPlatformTier,",
        "    pub slot_access: SlotAccess,",
        "    pub default_xml: Option<&'static str>,",
        "    pub control_wire: &'static [(&'static [usize], &'static str)],",
        "    pub wire_mappings: &'static [WireMapping],",
        "}",
        "",
        "impl TierPropertySpec {",
        "    /// Resolve an XML literal (e.g. `\"true\"`, `\"Left\"`) to its wire token(s).",
        "    #[must_use]",
        "    pub fn wire_for_xml(",
        "        &self,",
        "        xml_value: &str,",
        "    ) -> Option<&'static [(&'static [usize], &'static str)]> {",
        "        if self.default_xml == Some(xml_value) {",
        "            return Some(self.control_wire);",
        "        }",
        "        self.wire_mappings",
        "            .iter()",
        "            .find(|m| m.xml_value == xml_value)",
        "            .map(|m| m.wire_values)",
        "    }",
        "",
        "    /// Resolve a primary scalar wire token back to its XML literal.",
        "    #[must_use]",
        "    pub fn xml_for_wire(&self, wire_token: &str) -> Option<&'static str> {",
        "        let primary = match self.slot_access {",
        "            SlotAccess::Path(p) => p,",
        "            SlotAccess::MultiPath([first, ..]) => first,",
        "            _ => return None,",
        "        };",
        "        if self",
        "            .control_wire",
        "            .iter()",
        "            .any(|(p, v)| *p == primary && *v == wire_token)",
        "        {",
        "            return self.default_xml;",
        "        }",
        "        for m in self.wire_mappings {",
        "            if m.wire_values",
        "                .iter()",
        "                .any(|(p, v)| *p == primary && *v == wire_token)",
        "            {",
        "                return Some(m.xml_value);",
        "            }",
        "        }",
        "        None",
        "    }",
        "}",
        "",
        "/// Declarative schema of one managed-form property across platform tiers.",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]",
        "pub struct PropertySchema {",
        "    pub xcore_class: &'static str,",
        "    pub feature_name: &'static str,",
        "    pub xml_tag: &'static str,",
        "    pub value_kind: PropertyValueKind,",
        "    pub min_tier: FormPlatformTier,",
        "    pub max_tier: Option<FormPlatformTier>,",
        "    pub tiers: &'static [TierPropertySpec],",
        "}",
        "",
        "impl PropertySchema {",
        "    #[must_use]",
        "    pub const fn is_available_in(&self, tier: FormPlatformTier) -> bool {",
        "        let ge_min = (tier as u8) >= (self.min_tier as u8);",
        "        let le_max = match self.max_tier {",
        "            Some(max) => (tier as u8) <= (max as u8),",
        "            None => true,",
        "        };",
        "        ge_min && le_max",
        "    }",
        "",
        "    /// Resolve the effective wire layout for `tier` (inherits the latest `since_tier <= tier`).",
        "    #[must_use]",
        "    pub fn spec_for(&self, tier: FormPlatformTier) -> Option<&'static TierPropertySpec> {",
        "        if !self.is_available_in(tier) {",
        "            return None;",
        "        }",
        "        self.tiers",
        "            .iter()",
        "            .rev()",
        "            .find(|t| (t.since_tier as u8) <= (tier as u8))",
        "    }",
        "}",
        "",
    ]

    # 1. Generate CONTROL_KINDS
    lines.append("/// All oracle-measured managed-form control kinds across `8.3.27`, `8.5.1`, and `8.5.4`.")
    lines.append("pub const CONTROL_KINDS: &[ControlKindSchema] = &[")
    for xml_tag, base_cls, ext_cls in HOST_COMPOSITION:
        revs_entries: list[str] = []
        clsid: str | None = None
        category = "FormRoot" if xml_tag == "Form" else "Control"
        min_tier_name: str | None = None
        tag_order: list[str] = []

        for ver, tier_name in TIER_ORDER:
            p_data = by_ver[ver]
            ck = p_data["controlKinds"].get(xml_tag)
            if not ck or ck.get("status") != "accepted":
                continue
            if min_tier_name is None:
                min_tier_name = tier_name
            category = ck.get("category", category)
            if ck.get("clsid") and clsid is None:
                clsid = ck["clsid"]
            ev_rev = int(ck["elementRev"])
            ev_slots = int(ck["elementSlots"])
            sb = ck.get("subbag")
            if sb:
                sb_str = f"Some(SubBagSpec {{ slot: {sb['slot']}, rev: {sb['rev']}, len: {sb['len']} }})"
            else:
                sb_str = "None"
            revs_entries.append(
                f"            TierRevisionSpec {{ tier: FormPlatformTier::{tier_name}, element_rev: {ev_rev}, element_slots: {ev_slots}, subbag: {sb_str} }},"
            )
            ord_list = p_data.get("canonicalTagOrders", {}).get(xml_tag, [])
            if len(ord_list) >= len(tag_order):
                tag_order = ord_list

        if not revs_entries or min_tier_name is None:
            continue

        clsid_rs = f"Some({rs_str(clsid)})" if clsid else "None"
        base_rs = f"Some({rs_str(base_cls)})" if base_cls else "None"
        ext_rs = f"Some({rs_str(ext_cls)})" if ext_cls else "None"
        ord_rs = ", ".join(rs_str(t) for t in tag_order)

        lines.append("    ControlKindSchema {")
        lines.append(f"        xml_tag: {rs_str(xml_tag)},")
        lines.append(f"        category: {rs_str(category)},")
        lines.append(f"        clsid: {clsid_rs},")
        lines.append(f"        base_class: {base_rs},")
        lines.append(f"        ext_info_class: {ext_rs},")
        lines.append(f"        min_tier: FormPlatformTier::{min_tier_name},")
        lines.append("        revisions: &[")
        lines.extend(revs_entries)
        lines.append("        ],")
        lines.append(f"        canonical_xml_order: &[{ord_rs}],")
        lines.append("    },")
    lines.append("];")
    lines.append("")

    # 2. Generate PROPERTIES with compact per-tier delta inheritance
    all_classes = sorted(set().union(*(by_ver[v]["properties"].keys() for v, _ in TIER_ORDER)))
    prop_records: list[str] = []
    prop_count = 0
    multi_tier_delta_count = 0

    for cls_name in all_classes:
        all_feats = sorted(
            set().union(*(by_ver[v]["properties"].get(cls_name, {}).keys() for v, _ in TIER_ORDER))
        )
        for feat_name in all_feats:
            tier_specs: list[tuple[str, dict[str, Any]]] = []
            xml_tag = None
            value_kind = None
            for ver, tier_name in TIER_ORDER:
                rec = by_ver[ver]["properties"].get(cls_name, {}).get(feat_name)
                if rec and rec.get("summary") == "measured_slot":
                    sd = build_tier_spec_data(rec)
                    if sd is not None:
                        xml_tag = rec["xmlTag"]
                        value_kind = classify_value_kind(rec["modelType"])
                        tier_specs.append((tier_name, sd))
            if not tier_specs or xml_tag is None or value_kind is None:
                continue

            min_tier = tier_specs[0][0]
            max_tier = tier_specs[-1][0] if tier_specs[-1][0] != TIER_ORDER[-1][1] else None

            # Deduplicate identical consecutive tier specs (delta inheritance!)
            deduped: list[tuple[str, dict[str, Any]]] = []
            for tname, sd in tier_specs:
                if not deduped or deduped[-1][1] != sd:
                    deduped.append((tname, sd))
            if len(deduped) > 1:
                multi_tier_delta_count += 1

            max_tier_rs = f"Some(FormPlatformTier::{max_tier})" if max_tier else "None"

            prop_records.append("    PropertySchema {")
            prop_records.append(f"        xcore_class: {rs_str(cls_name)},")
            prop_records.append(f"        feature_name: {rs_str(feat_name)},")
            prop_records.append(f"        xml_tag: {rs_str(xml_tag)},")
            prop_records.append(f"        value_kind: {value_kind},")
            prop_records.append(f"        min_tier: FormPlatformTier::{min_tier},")
            prop_records.append(f"        max_tier: {max_tier_rs},")
            prop_records.append("        tiers: &[")
            for tname, sd in deduped:
                def_rs = f"Some({rs_str(sd['default_xml'])})" if sd["default_xml"] is not None else "None"
                ctrl_rs = ", ".join(
                    f"({format_usize_slice(nums)}, {rs_str(val)})" for nums, val in sd["ctrl_pairs"]
                )
                prop_records.append("            TierPropertySpec {")
                prop_records.append(f"                since_tier: FormPlatformTier::{tname},")
                prop_records.append(f"                slot_access: {sd['slot_access_rs']},")
                prop_records.append(f"                default_xml: {def_rs},")
                prop_records.append(f"                control_wire: &[{ctrl_rs}],")
                if sd["mappings"]:
                    prop_records.append("                wire_mappings: &[")
                    for xval, pairs in sd["mappings"]:
                        p_rs = ", ".join(f"({format_usize_slice(nums)}, {rs_str(val)})" for nums, val in pairs)
                        prop_records.append(
                            f"                    WireMapping {{ xml_value: {rs_str(xval)}, wire_values: &[{p_rs}] }},"
                        )
                    prop_records.append("                ],")
                else:
                    prop_records.append("                wire_mappings: &[],")
                prop_records.append("            },")
            prop_records.append("        ],")
            prop_records.append("    },")
            prop_count += 1

    lines.append(
        f"/// All {prop_count} oracle-measured managed-form property schemas ({multi_tier_delta_count} with per-tier wire deltas)."
    )
    lines.append("pub const PROPERTIES: &[PropertySchema] = &[")
    lines.extend(prop_records)
    lines.append("];")
    lines.append("")

    # 3. Lookup helpers + unit tests
    lines.extend([
        "/// Look up a control kind schema by its Designer XML tag (e.g. `\"Form\"`, `\"InputField\"`, `\"Table\"`).",
        "#[must_use]",
        "pub fn control_kind_schema(xml_tag: &str) -> Option<&'static ControlKindSchema> {",
        "    CONTROL_KINDS.iter().find(|k| k.xml_tag == xml_tag)",
        "}",
        "",
        "/// Iterate over all properties applicable to `xml_tag` (composing base class + `*ExtInfo` class)",
        "/// available in `tier`.",
        "pub fn properties_for_element(",
        "    xml_tag: &str,",
        "    tier: FormPlatformTier,",
        ") -> impl Iterator<Item = &'static PropertySchema> {",
        "    let schema = control_kind_schema(xml_tag);",
        "    let base = schema.and_then(|s| s.base_class);",
        "    let ext = schema.and_then(|s| s.ext_info_class);",
        "    PROPERTIES.iter().filter(move |p| {",
        "        p.is_available_in(tier)",
        "            && (base == Some(p.xcore_class) || ext == Some(p.xcore_class))",
        "    })",
        "}",
        "",
        "/// Look up a single property on `host_xml_tag` by its Designer XML property tag.",
        "///",
        "/// When both the base class and `*ExtInfo` define a property with the same XML tag,",
        "/// the more specific `*ExtInfo` definition wins.",
        "#[must_use]",
        "pub fn property_by_xml_tag(",
        "    host_xml_tag: &str,",
        "    prop_xml_tag: &str,",
        "    tier: FormPlatformTier,",
        ") -> Option<&'static PropertySchema> {",
        "    let schema = control_kind_schema(host_xml_tag)?;",
        "    if let Some(ext) = schema.ext_info_class",
        "        && let Some(found) = PROPERTIES.iter().find(|p| {",
        "            p.xcore_class == ext && p.xml_tag == prop_xml_tag && p.is_available_in(tier)",
        "        })",
        "    {",
        "        return Some(found);",
        "    }",
        "    let base = schema.base_class?;",
        "    PROPERTIES.iter().find(|p| {",
        "        p.xcore_class == base && p.xml_tag == prop_xml_tag && p.is_available_in(tier)",
        "    })",
        "}",
        "",
        "/// Return the canonical XML child-tag order observed for `host_xml_tag`.",
        "#[must_use]",
        "pub fn canonical_xml_order(host_xml_tag: &str) -> &'static [&'static str] {",
        "    control_kind_schema(host_xml_tag)",
        "        .map(|k| k.canonical_xml_order)",
        "        .unwrap_or(&[])",
        "}",
        "",
        "#[cfg(test)]",
        "mod tests {",
        "    use super::*;",
        "",
        "    #[test]",
        "    fn covers_all_three_tiers_and_36_control_kinds() {",
        "        assert_eq!(CONTROL_KINDS.len(), 36);",
        "        assert!(PROPERTIES.len() >= 540);",
        "        let form = control_kind_schema(\"Form\").expect(\"Form kind\");",
        "        assert_eq!(",
        "            form.revision_for(FormPlatformTier::V8_3_27).unwrap().element_rev,",
        "            50",
        "        );",
        "        assert_eq!(",
        "            form.revision_for(FormPlatformTier::V8_5_1).unwrap().element_rev,",
        "            59",
        "        );",
        "        assert_eq!(",
        "            form.revision_for(FormPlatformTier::V8_5_4).unwrap().element_rev,",
        "            59",
        "        );",
        "",
        "        let pic = control_kind_schema(\"PictureField\").expect(\"PictureField\");",
        "        assert_eq!(",
        "            pic.revision_for(FormPlatformTier::V8_3_27)",
        "                .unwrap()",
        "                .subbag",
        "                .unwrap()",
        "                .rev,",
        "            10",
        "        );",
        "        assert_eq!(",
        "            pic.revision_for(FormPlatformTier::V8_5_1)",
        "                .unwrap()",
        "                .subbag",
        "                .unwrap()",
        "                .rev,",
        "            12",
        "        );",
        "        assert_eq!(",
        "            pic.revision_for(FormPlatformTier::V8_5_4)",
        "                .unwrap()",
        "                .subbag",
        "                .unwrap()",
        "                .rev,",
        "            14",
        "        );",
        "",
        "        let rep = control_kind_schema(\"RepresentableDocumentField\")",
        "            .expect(\"RepresentableDocumentField\");",
        "        assert_eq!(rep.min_tier, FormPlatformTier::V8_5_4);",
        "        assert!(rep.revision_for(FormPlatformTier::V8_3_27).is_none());",
        "        assert!(rep.revision_for(FormPlatformTier::V8_5_4).is_some());",
        "    }",
        "",
        "    #[test]",
        "    fn composes_base_and_extinfo_with_per_tier_deltas() {",
        "        // CellHyperlink writes slot [22] on 8.3.27 and correlated [22, 72, 73] on 8.5.1+!",
        "        let cell_hl = property_by_xml_tag(\"InputField\", \"CellHyperlink\", FormPlatformTier::V8_3_27)",
        "            .expect(\"CellHyperlink in 8.3.27\");",
        "        let s83 = cell_hl.spec_for(FormPlatformTier::V8_3_27).unwrap();",
        "        let s85 = cell_hl.spec_for(FormPlatformTier::V8_5_1).unwrap();",
        "        assert_eq!(s83.slot_access, SlotAccess::Path(&[22]));",
        "        assert_eq!(s83.default_xml, Some(\"false\"));",
        "        assert_eq!(s83.xml_for_wire(\"1\"), Some(\"true\"));",
        "        assert_eq!(s85.slot_access, SlotAccess::MultiPath(&[&[22], &[72], &[73]]));",
        "",
        "        // 8.5.1-only FormField property gated out of 8.3.27",
        "        assert!(property_by_xml_tag(\"InputField\", \"AppearanceInCard\", FormPlatformTier::V8_3_27).is_none());",
        "        let card = property_by_xml_tag(\"InputField\", \"AppearanceInCard\", FormPlatformTier::V8_5_1)",
        "            .expect(\"AppearanceInCard in 8.5.1\");",
        "        let scard = card.spec_for(FormPlatformTier::V8_5_1).unwrap();",
        "        assert_eq!(scard.slot_access, SlotAccess::Path(&[65]));",
        "        assert_eq!(scard.default_xml, Some(\"Auto\"));",
        "        assert_eq!(scard.xml_for_wire(\"1\"), Some(\"Extended\"));",
        "",
        "        // InputFieldExtInfo property composed onto InputField",
        "        let cap = property_by_xml_tag(",
        "            \"InputField\",",
        "            \"AutoCapitalizationOnTextInput\",",
        "            FormPlatformTier::V8_3_27,",
        "        )",
        "        .expect(\"AutoCapitalizationOnTextInput\");",
        "        let scap = cap.spec_for(FormPlatformTier::V8_3_27).unwrap();",
        "        assert_eq!(scap.slot_access, SlotAccess::Path(&[39, 59]));",
        "        assert_eq!(scap.xml_for_wire(\"2\"), Some(\"Words\"));",
        "    }",
        "}",
        "",
    ])

    return "\n".join(lines)


def format_with_rustfmt(source: str) -> str:
    res = subprocess.run(
        ["rustfmt", "--edition", "2024"],
        input=source,
        text=True,
        capture_output=True,
        check=True,
    )
    return res.stdout.replace("\r\n", "\n")


def main() -> int:
    ap = argparse.ArgumentParser(description="Generate ibcmd-form-schema/src/oracle_schema.rs from Phase 0 oracle matrix")
    ap.add_argument("--repo-root", default=str(Path(__file__).resolve().parent.parent))
    ap.add_argument("--check", action="store_true", help="Verify generated file is up to date without writing")
    args = ap.parse_args()

    repo_root = Path(args.repo_root).resolve()
    matrix_path = repo_root / "crates" / "ibcmd-schema" / "data" / "form-oracle-matrix-8.3.27-8.5.1-8.5.4.json"
    out_path = repo_root / "crates" / "ibcmd-form-schema" / "src" / "oracle_schema.rs"

    matrix = json.loads(matrix_path.read_text(encoding="utf-8"))
    generated = format_with_rustfmt(build_rust_source(matrix))

    if args.check:
        if not out_path.exists():
            print(f"MISSING: {out_path}", file=sys.stderr)
            return 1
        existing = out_path.read_text(encoding="utf-8").replace("\r\n", "\n")
        if existing != generated:
            print(f"OUT OF DATE: {out_path} — re-run `python tools/generate_form_schema.py`", file=sys.stderr)
            return 1
        print(f"OK: {out_path} is up to date ({len(generated)} bytes)")
        return 0

    out_path.write_text(generated, encoding="utf-8", newline="\n")
    print(f"Generated {out_path} ({len(generated)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
