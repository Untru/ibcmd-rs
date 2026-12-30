#!/usr/bin/env python3
"""Supplementary clean-room measurements for managed forms (#1622)."""

from __future__ import annotations

import argparse
import json
from collections import Counter
from pathlib import Path

import form_oracle as fo

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "crates/ibcmd-schema/data"
SEMANTICS = DATA / "edt-2025.2.3-feature-semantics.json"
MATRIX = DATA / "form-oracle-matrix-8.3.27-8.5.1-8.5.4.json"
TEMPLATES = {kind: snippet for kind, _, snippet in fo.CONTROL_KIND_TEMPLATES}
HOSTS = ["Form", *TEMPLATES]
SHARED = {
    "FormField", "FormGroup", "Decoration", "Addition", "Group", "DataItem",
    "FormItem", "Visible", "Titled", "TitleStyle", "TooltipContainer",
    "EventHandler", "EventHandlerContainer", "AdditionContainer", "CommandBarHolder",
    "ContextMenuHolder", "ExtendedTooltipHolder", "FormItemContainer", "TableHolder",
}
STRUCTURED = {
    "LocalStringMapEntry", "AbstractDataPath", "Command", "Value", "TypeDescription",
    "FormChoiceListDesTimeValue", "ChoiceParameter", "FormChoiceParameterLink",
    "FormTypeLink", "FormAttribute", "FormCommand", "FormParameter", "FormItem",
}
SPECIAL = {
    "AbstractFormAttribute": "Attribute", "FormAttribute": "Attribute",
    "FormCommand": "Command", "FormParameter": "Parameter",
    "CommandHandler": "Command", "FormCommandHandlerContainer": "Command",
    "FormAttributeAdditionalColumns": "Attribute", "FormChoiceListDesTimeValue": "InputField",
    "FormChoiceParameterLink": "InputField", "FormTypeLink": "InputField",
    "ContextMenu": "ContextMenu", "AutoCommandBar": "AutoCommandBar",
    "AbstractDataPath": "InputField",
}


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def inventory():
    """Separate source coverage from the potentially many measurements per key."""
    package = next(p for p in read(SEMANTICS)["packages"] if p["resource"] == "model/Form.xcore")
    prior = read(MATRIX)["platforms"][0]["properties"]
    groups = {"skipped_no_probe_generator": "A", "skipped_complex_reference": "B"}
    plan = {}
    for classifier in package["classifiers"]:
        cls = classifier["name"]
        for feature in classifier["features"]:
            name, kind = feature["name"], feature["modelType"]
            key = f"{cls}.{name}"
            if key in plan:
                raise ValueError(f"duplicate feature {key}")
            old = prior.get(cls, {}).get(name)
            group = "C" if old is None else "phase0" if "probes" in old else groups[old["status"]]
            row = plan[key] = dict(group=group, modelType=kind, hosts=[], account="supplement",
                                   xmlTag=fo.feature_to_xml_tag(name))
            if group == "phase0":
                row["account"] = "phase0"
                # Repeat sparse domains and lists at the original generator's cap.
                if cls not in SHARED and len(old["probes"]) not in (1, 12) and kind != "int":
                    continue
            if group == "C" and "transient" in feature["qualifiers"]:
                row["account"] = "transient"
                continue
            if (group == "B" and kind not in STRUCTURED or
                    group == "C" and cls not in SPECIAL and cls not in SHARED or
                    key == "FormAttribute.extInfo"):
                row.update(account="not_probed", reason="stage 2")
                continue
            if cls in SHARED:
                row["hosts"] = HOSTS
            elif cls in SPECIAL:
                row["hosts"] = [SPECIAL[cls]]
            else:
                row["hosts"] = [fo.XCORE_CLASS_TO_HOST[cls]]
    if len(plan) != 919:
        raise ValueError("unexpected Form.xcore catalogue")
    return plan


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_subparsers(required=True).add_parser("plan")
    parser.parse_args()
    plan = inventory()
    print(json.dumps(dict(groups=Counter(r["group"] for r in plan.values()),
                          accounts=Counter(r["account"] for r in plan.values()),
                          features=plan), indent=2))


if __name__ == "__main__":
    main()
